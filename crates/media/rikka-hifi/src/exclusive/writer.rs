use std::os::fd::BorrowedFd;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use alsa::pcm::{IO, PCM, State};
use alsa::poll::Descriptors as _;
use rikka_hifi_core::Playhead;
use rikka_worker::{EventFd, Stop, Worker};
use rustix::time::{ClockId, clock_gettime};

use crate::exclusive::monitor::Feed;
use crate::exclusive::pcm::PcmDevice;
use crate::exclusive::realtime;
use crate::notice::{Notice, Notifier};
use crate::ring::{Ring, RingReader};

pub(crate) const NAME: &str = "rikka-hifi-alsa";

const RESUME_ATTEMPTS: usize = 50;
const RESUME_RETRY_INTERVAL: Duration = Duration::from_millis(20);

pub(crate) struct Control {
    stop: AtomicBool,
    paused: AtomicBool,
    ring: Arc<Ring>,
}

impl Control {
    pub(crate) fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Release);
        self.ring.wake_consumer();
    }
}

impl Stop for Control {
    fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.ring.wake_consumer();
    }
}

pub(crate) fn spawn(
    pcm_device: PcmDevice,
    reader: RingReader,
    filled: EventFd,
    feed: Option<Feed>,
    notifier: Notifier,
) -> Result<Worker<Arc<Control>>, String> {
    let control = Arc::new(Control {
        stop: AtomicBool::new(false),
        paused: AtomicBool::new(false),
        ring: Arc::clone(reader.ring()),
    });
    let writing = Arc::clone(&control);
    Worker::spawn(NAME, control, move || {
        Ok::<_, std::convert::Infallible>(move || {
            realtime::request_realtime();
            Writer {
                pcm_device,
                control: writing,
                reader,
                filled,
                feed,
                notifier,
            }
            .run();
        })
    })
    .map_err(|error| error.to_string())
}

struct Writer {
    pcm_device: PcmDevice,
    control: Arc<Control>,
    reader: RingReader,
    filled: EventFd,
    feed: Option<Feed>,
    notifier: Notifier,
}

enum Interrupted {
    Lost(alsa::Error),
    Stopped,
}

impl Writer {
    fn run(mut self) {
        let pcm = &self.pcm_device.pcm;
        let io = pcm.io_bytes();
        let ring = Arc::clone(&self.control.ring);
        let period = self.pcm_device.period;
        let frame = ring.frame();
        let output = self.pcm_device.frame;
        let slot = frame - output;
        let split_frames = if slot == 0 { 0 } else { period };
        let mut chunk = vec![0; period * frame];
        let mut carried_frames = vec![0; split_frames * output];
        let mut heard_frames = vec![0; split_frames * slot];
        let mut written = 0;
        let mut discard_epoch = ring.discards();
        let mut paused = false;
        loop {
            if self.control.stop.load(Ordering::Acquire) {
                stop(pcm);
                return;
            }
            if state(pcm) == State::Disconnected {
                self.notifier
                    .send(Notice::Lost("device disconnected".to_owned()));
                return;
            }
            let pause_requested = self.control.paused.load(Ordering::Acquire);
            if pause_requested != paused {
                paused = pause_requested;
                self.pause(pcm, paused);
                self.measure(pcm, written);
            }
            if paused {
                self.wait_for_resume(pcm);
                continue;
            }
            if ring.discards() != discard_epoch {
                discard_epoch = ring.discards();
                restart(pcm);
                self.measure(pcm, written);
            }
            let pulled = self.reader.pull(&mut chunk);
            if pulled == 0 {
                if state(pcm) == State::Prepared
                    && pcm.avail().is_ok_and(|room| room < self.pcm_device.buffer)
                    && let Err(error) = pcm.start()
                {
                    tracing::debug!(%error, "failed to start PCM");
                }
                self.measure(pcm, written);
                self.wait(self.period());
                continue;
            }
            let pulled = &chunk[..pulled];
            let (carried, heard) = if slot == 0 {
                (pulled, pulled)
            } else {
                let frames = pulled.len() / frame;
                split(
                    pulled,
                    frame,
                    output,
                    &mut carried_frames,
                    &mut heard_frames,
                );
                (
                    &carried_frames[..frames * output],
                    &heard_frames[..frames * slot],
                )
            };
            let first = written;
            let result = self.write(pcm, &io, carried, discard_epoch, &mut written);
            if let Some(feed) = self.feed.as_mut() {
                feed.forward(first, written - first, heard);
            }
            match result {
                Ok(()) => self.measure(pcm, written),
                Err(Interrupted::Stopped) => {}
                Err(Interrupted::Lost(error)) => {
                    self.notifier.send(Notice::Lost(error.to_string()));
                    return;
                }
            }
        }
    }

    fn write(
        &self,
        pcm: &PCM,
        io: &IO<'_, u8>,
        bytes: &[u8],
        discard_epoch: u64,
        written: &mut u64,
    ) -> Result<(), Interrupted> {
        let frame = self.pcm_device.frame;
        let mut rest = bytes;
        while !rest.is_empty() {
            if self.control.stop.load(Ordering::Acquire)
                || self.control.paused.load(Ordering::Acquire)
                || self.control.ring.discards() != discard_epoch
            {
                return Err(Interrupted::Stopped);
            }
            match io.writei(rest) {
                Ok(frames) => {
                    rest = &rest[(frames * frame).min(rest.len())..];
                    *written += frames as u64;
                }
                Err(error) => match error.errno() {
                    libc::EAGAIN => {
                        if let Err(error) = pcm.wait(Some(wait_millis(self.period() * 4))) {
                            recover(pcm, error)?;
                        }
                    }
                    _ => recover(pcm, error)?,
                },
            }
        }
        Ok(())
    }

    fn pause(&self, pcm: &PCM, paused: bool) {
        if self.pcm_device.can_pause {
            let switched = match (paused, state(pcm)) {
                (true, State::Running) => pcm.pause(true),
                (false, State::Paused) => pcm.pause(false),
                _ => Ok(()),
            };
            if let Err(error) = switched {
                tracing::debug!(%error, paused, "failed to pause PCM, restarting it");
                restart(pcm);
            }
        } else if paused {
            restart(pcm);
        }
    }

    fn measure(&self, pcm: &PCM, written: u64) {
        let current = state(pcm);
        let delay = match current {
            State::Running | State::Paused | State::Prepared => pcm.delay().unwrap_or(0),
            _ => 0,
        };
        let delay = u64::try_from(delay).unwrap_or(0);
        self.reader.set_latency(delay);
        if let Some(feed) = &self.feed {
            feed.publish((current == State::Running).then(|| Playhead {
                position: written.saturating_sub(delay),
                at: monotonic_nanos(),
            }));
        }
    }

    fn period(&self) -> Duration {
        self.pcm_device.period_time
    }

    fn wait(&self, timeout: Duration) {
        if let Err(error) = self.filled.wait_timeout(timeout) {
            tracing::debug!(%error, "failed to wait for audio data");
        }
        self.filled.drain();
    }

    fn wait_for_resume(&self, pcm: &PCM) {
        if !matches!(state(pcm), State::Paused | State::Prepared) {
            restart(pcm);
        }
        let descriptor = match pcm.get() {
            Ok(descriptors) => descriptors.first().map(|descriptor| descriptor.fd),
            Err(error) => {
                tracing::debug!(%error, "failed to read PCM poll descriptors");
                None
            }
        };
        let waited = match descriptor {
            Some(fd) => {
                let device = unsafe { BorrowedFd::borrow_raw(fd) };
                self.filled.wait_readable(device, None).map(drop)
            }
            None => self.filled.wait(),
        };
        if let Err(error) = waited {
            tracing::debug!(%error, "failed to wait while paused");
        }
        self.filled.drain();
    }
}

fn split(frames: &[u8], frame: usize, output: usize, carried: &mut [u8], heard: &mut [u8]) {
    let chunks = frames
        .chunks_exact(frame)
        .zip(carried.chunks_exact_mut(output))
        .zip(heard.chunks_exact_mut(frame - output));
    for ((frame, carried), heard) in chunks {
        let (output_frame, monitored) = frame.split_at(output);
        carried.copy_from_slice(output_frame);
        heard.copy_from_slice(monitored);
    }
}

fn monotonic_nanos() -> u64 {
    let now = clock_gettime(ClockId::Monotonic);
    let elapsed = Duration::new(
        now.tv_sec.max(0) as u64,
        now.tv_nsec.clamp(0, 999_999_999) as u32,
    );
    u64::try_from(elapsed.as_nanos()).unwrap_or(u64::MAX)
}

fn state(pcm: &PCM) -> State {
    let raw = i64::from(pcm.state_raw());
    State::all()
        .iter()
        .copied()
        .find(|state| *state as i64 == raw)
        .unwrap_or(State::Disconnected)
}

fn stop(pcm: &PCM) {
    if let Err(error) = pcm.drop() {
        tracing::debug!(%error, "failed to stop PCM");
    }
}

fn restart(pcm: &PCM) {
    stop(pcm);
    if let Err(error) = pcm.prepare() {
        tracing::debug!(%error, "failed to prepare PCM");
    }
}

fn recover(pcm: &PCM, error: alsa::Error) -> Result<(), Interrupted> {
    match error.errno() {
        libc::EPIPE => pcm.prepare().map_err(Interrupted::Lost),
        libc::ESTRPIPE => {
            for _ in 0..RESUME_ATTEMPTS {
                match pcm.resume() {
                    Ok(()) => return Ok(()),
                    Err(again) if again.errno() == libc::EAGAIN => {
                        std::thread::sleep(RESUME_RETRY_INTERVAL);
                    }
                    Err(_) => break,
                }
            }
            pcm.prepare().map_err(Interrupted::Lost)
        }
        _ => Err(Interrupted::Lost(error)),
    }
}

fn wait_millis(patience: Duration) -> u32 {
    u32::try_from(patience.as_millis())
        .unwrap_or(u32::MAX)
        .max(1)
}
