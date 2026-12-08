use libspa::pod::Pod;
use libspa::utils::Direction;
use pipewire::core::CoreRc;
use pipewire::keys;
use pipewire::properties::properties;
use pipewire::stream::{Stream, StreamFlags, StreamListener, StreamRc, StreamState};
use rikka_hifi_core::{Follower, Monitor, MonitorDecoder};

use crate::exclusive::monitor::feed::Intake;
use crate::identity::Identity;

const SAMPLE: usize = size_of::<f32>();
const BACKLOG_SECONDS: usize = 1;
const SCRATCH_FRAMES: usize = 8192;
const NANOS_PER_SECOND: u64 = 1_000_000_000;
const SESSION_PRIORITY: &str = "0";

pub(super) struct Setup {
    pub(super) identity: Identity,
    pub(super) node: String,
    pub(super) description: String,
    pub(super) monitor: Monitor,
}

pub(super) struct Publishing {
    stream: StreamRc,
    _listener: StreamListener<()>,
}

impl Publishing {
    pub(super) fn connect(
        core: &CoreRc,
        setup: &Setup,
        intake: Intake,
    ) -> Result<Publishing, pipewire::Error> {
        let monitor = setup.monitor;
        let identity = &setup.identity;
        let mut props = properties! {
            *keys::MEDIA_TYPE => "Audio",
            *keys::MEDIA_CLASS => "Audio/Source",
            *keys::DEVICE_CLASS => "monitor",
            *keys::NODE_NAME => setup.node.clone(),
            *keys::NODE_DESCRIPTION => setup.description.clone(),
            *keys::NODE_VIRTUAL => "true",
            *keys::PRIORITY_SESSION => SESSION_PRIORITY,
            *keys::APP_NAME => identity.name.clone(),
            *keys::APP_ID => identity.id.clone(),
            rikka_pipewire::EXCLUSIVE_MONITOR => "true",
        };
        if let Some(icon) = &identity.icon {
            props.insert(*keys::APP_ICON_NAME, icon.clone());
        }
        let stream = StreamRc::new(core.clone(), &setup.description, props)?;

        let listening = intake.listening();
        let mut following = Following::new(intake, monitor);
        let listener = stream
            .add_local_listener_with_user_data(())
            .state_changed(move |_, (), _, state| {
                listening.set(matches!(state, StreamState::Streaming));
            })
            .process(move |stream, ()| following.fill(stream))
            .register()?;

        let format = rikka_pipewire::float_format(Some(monitor.rate()), Some(monitor.channels()));
        let format = Pod::from_bytes(&format).ok_or(pipewire::Error::CreationFailed)?;
        stream.connect(
            Direction::Output,
            None,
            StreamFlags::MAP_BUFFERS | StreamFlags::RT_PROCESS,
            &mut [format],
        )?;
        Ok(Publishing {
            stream,
            _listener: listener,
        })
    }

    pub(super) fn set_active(&self, active: bool) {
        if let Err(error) = self.stream.set_active(active) {
            tracing::debug!("failed to set the monitor's active state: {error}");
        }
    }
}

struct Following {
    intake: Intake,
    monitor: Monitor,
    decoder: MonitorDecoder,
    follower: Follower,
    expected: Option<u64>,
    heard: u64,
    units: Vec<u8>,
    decoded: Vec<f32>,
    samples: Vec<f32>,
    unmatched: bool,
}

impl Following {
    fn new(intake: Intake, monitor: Monitor) -> Following {
        let channels = usize::from(monitor.channels());
        let mut decoder = monitor.decoder();
        decoder.reserve(SCRATCH_FRAMES);
        Following {
            intake,
            monitor,
            decoder,
            follower: Follower::new(
                monitor.channels(),
                monitor.rate(),
                monitor.rate() as usize * BACKLOG_SECONDS,
            ),
            expected: None,
            heard: 0,
            units: vec![0; SCRATCH_FRAMES * monitor.unit_bytes()],
            decoded: Vec::with_capacity(SCRATCH_FRAMES * channels),
            samples: vec![0.0; SCRATCH_FRAMES * channels],
            unmatched: false,
        }
    }

    fn fill(&mut self, stream: &Stream) {
        self.receive();
        let due = self.due(stream);
        let Some(mut buffer) = stream.dequeue_buffer() else {
            return;
        };
        let requested = usize::try_from(buffer.requested()).unwrap_or(usize::MAX);
        let Some(data) = buffer.datas_mut().first_mut() else {
            return;
        };
        let frame = usize::from(self.monitor.channels()) * SAMPLE;
        let filled = match data.data() {
            Some(bytes) => {
                let fitting = bytes.len() / frame;
                let frames = if requested == 0 {
                    fitting
                } else {
                    requested.min(fitting)
                };
                let correction = self.render(due, &mut bytes[..frames * frame]);
                self.match_rate(stream, correction);
                frames * frame
            }
            None => 0,
        };
        let chunk = data.chunk_mut();
        *chunk.offset_mut() = 0;
        *chunk.stride_mut() = i32::try_from(frame).unwrap_or(i32::MAX);
        *chunk.size_mut() = u32::try_from(filled).unwrap_or(u32::MAX);
    }

    fn render(&mut self, due: Option<f64>, area: &mut [u8]) -> f64 {
        let (unaligned, samples, _) = unsafe { area.align_to_mut::<f32>() };
        if unaligned.is_empty() {
            return self.follower.fill(due, samples);
        }
        let wanted = area.len() / SAMPLE;
        if self.samples.len() < wanted {
            self.samples.resize(wanted, 0.0);
        }
        let samples = &mut self.samples[..wanted];
        let correction = self.follower.fill(due, samples);
        for (out, sample) in area.as_chunks_mut::<SAMPLE>().0.iter_mut().zip(&*samples) {
            *out = sample.to_ne_bytes();
        }
        correction
    }

    fn receive(&mut self) {
        let channels = usize::from(self.monitor.channels());
        let unit = self.monitor.unit_bytes();
        let per_frame = u64::from(self.monitor.output_frames_per_frame());
        let Following {
            intake,
            decoder,
            follower,
            expected,
            heard,
            units,
            decoded,
            ..
        } = self;
        intake.receive(units, |first, bytes| {
            if *expected != Some(first) {
                decoder.reset();
                *heard = first.div_ceil(per_frame);
            }
            decoded.clear();
            decoder.decode(bytes, decoded);
            follower.hear(*heard, decoded);
            *heard += (decoded.len() / channels) as u64;
            *expected = Some(first + (bytes.len() / unit) as u64);
        });
    }

    fn due(&self, stream: &Stream) -> Option<f64> {
        let time = stream.time().ok()?;
        let now = u64::try_from(time.now()).ok().filter(|now| *now > 0)?;
        let ahead = time.buffered() * NANOS_PER_SECOND / u64::from(self.monitor.rate().max(1));
        let heard = self
            .intake
            .playhead()?
            .heard_at(now + ahead, self.monitor.output_rate());
        Some(heard / f64::from(self.monitor.output_frames_per_frame()))
    }

    fn match_rate(&mut self, stream: &Stream, correction: f64) {
        let result = unsafe { pipewire::sys::pw_stream_set_rate(stream.as_raw_ptr(), correction) };
        if result < 0 && !self.unmatched {
            self.unmatched = true;
            tracing::debug!(result, "the monitor stream has no adaptive resampler");
        }
    }
}
