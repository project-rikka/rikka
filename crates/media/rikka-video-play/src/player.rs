use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, sync_channel};
use std::time::Duration;

use rikka_ffmpeg::Interrupt;
use rikka_types::{Locator, MediaClock};
use rikka_worker::Stop;

use rikka_gpu::TextureFormat;
use rikka_gpu::{TextureId, Uploads, VideoDeviceHandles};

use crate::clock::PlaybackClock;
use crate::mailbox::{Mailbox, Wake};
use crate::worker::{Control, DecodedFrame, Event, Payload, Worker};
use rikka_video_core::VideoInfo;
use rikka_video_core::decode::Decoder;
use rikka_video_core::demux::Demuxer;
use rikka_video_core::hw::HwDevice;
use rikka_video_core::init;
use rikka_video_core::interop;
use rikka_video_core::readahead::{Reach, Readahead};
use rikka_video_core::reaper::{self, Reaped};
use rikka_video_core::{Error, Result};

const PRESENT_SLACK_US: i64 = 2_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Playing,
    Paused,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeBackend {
    Auto,
    VulkanVideo,
    Software,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Feed {
    Anchoring,
    Flowing,
    Draining,
}

#[derive(Clone, Copy, Debug)]
struct Now {
    lap: Option<u64>,
    us: i64,
    rate: f64,
}

impl Now {
    fn ahead_us(self, frame: &DecodedFrame) -> Option<i64> {
        match self.lap {
            Some(lap) if frame.lap < lap => Some(i64::MIN),
            Some(lap) if frame.lap > lap => None,
            _ => Some(frame.pts_us - PRESENT_SLACK_US - self.us),
        }
    }

    fn is_due(self, frame: &DecodedFrame) -> bool {
        self.ahead_us(frame).is_some_and(|ahead| ahead <= 0)
    }
}

pub struct VideoPlayer {
    texture: TextureId,
    info: VideoInfo,
    accelerated: bool,
    clock: PlaybackClock,
    follow: Option<MediaClock>,
    state: PlaybackState,
    feed: Feed,
    generation: u64,
    settled: bool,
    video_device: Option<VideoDeviceHandles>,
    stashed: Option<DecodedFrame>,
    running: Running,
    fatal: Option<String>,
}

struct Running {
    mailbox: Arc<Mailbox>,
    readahead: Arc<Readahead>,
    _worker: Reaped<Halt>,
}

struct Halt {
    mailbox: Arc<Mailbox>,
    interrupt: Interrupt,
}

impl Stop for Halt {
    fn stop(&self) {
        self.mailbox.stop();
        self.interrupt.interrupt();
    }
}

struct Abandoning {
    interrupt: Interrupt,
    settled: Arc<AtomicBool>,
}

impl Stop for Abandoning {
    fn stop(&self) {
        if !self.settled.load(Ordering::Acquire) {
            self.interrupt.interrupt();
        }
    }
}

#[derive(Debug)]
pub struct Opening {
    ready: Receiver<Result<Ready>>,
    settled: Arc<AtomicBool>,
    _thread: Option<Reaped<Abandoning>>,
}

pub struct Ready {
    info: VideoInfo,
    accelerated: bool,
    video_device: Option<VideoDeviceHandles>,
    running: Running,
}

impl Opening {
    pub fn ready(&mut self) -> Option<Result<Ready>> {
        match self.ready.try_recv() {
            Ok(ready) => {
                self.settled.store(true, Ordering::Release);
                Some(ready)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => {
                Some(Err(Error::Worker("video open thread exited".into())))
            }
        }
    }

    pub fn wait(self) -> Result<Ready> {
        let ready = self
            .ready
            .recv()
            .unwrap_or_else(|_| Err(Error::Worker("video open thread exited".into())));
        self.settled.store(true, Ordering::Release);
        ready
    }
}

impl Ready {
    #[must_use]
    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    #[must_use]
    pub fn is_hardware_accelerated(&self) -> bool {
        self.accelerated
    }

    pub fn play_on(self, uploads: &Uploads) -> Result<VideoPlayer> {
        let texture = uploads.blank(self.info.width, self.info.height)?;
        Ok(VideoPlayer {
            texture,
            info: self.info,
            accelerated: self.accelerated,
            clock: PlaybackClock::new(),
            follow: None,
            state: PlaybackState::Paused,
            feed: Feed::Anchoring,
            generation: 0,
            settled: false,
            video_device: self.video_device,
            stashed: None,
            running: self.running,
            fatal: None,
        })
    }
}

impl std::fmt::Debug for Ready {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ready")
            .field("info", &self.info)
            .finish_non_exhaustive()
    }
}

impl VideoPlayer {
    pub fn open(uploads: &Uploads, locator: impl Into<Locator>) -> Result<Self> {
        Self::open_with(uploads, locator, DecodeBackend::Auto)
    }

    pub fn open_with(
        uploads: &Uploads,
        locator: impl Into<Locator>,
        backend: DecodeBackend,
    ) -> Result<Self> {
        let device = uploads.video_device();
        Self::opening(device, locator.into(), backend, || {})
            .wait()?
            .play_on(uploads)
    }

    #[must_use]
    pub fn opening(
        device: Option<VideoDeviceHandles>,
        locator: Locator,
        backend: DecodeBackend,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> Opening {
        let wake: Wake = Arc::new(wake);
        let (sender, ready) = sync_channel(1);
        let answer = sender.clone();
        let interrupt = Interrupt::new();
        let settled = Arc::new(AtomicBool::new(false));
        let abandoning = Abandoning {
            interrupt: interrupt.clone(),
            settled: Arc::clone(&settled),
        };
        let started = reaper::spawn("rikka-video-open", abandoning, move || {
            let prepared = prepare(
                device.as_ref(),
                &locator,
                backend,
                Arc::clone(&wake),
                interrupt,
            );
            if sender.send(prepared).is_ok() {
                wake();
            }
        });
        let thread = match started {
            Ok(thread) => Some(thread),
            Err(error) => {
                if answer.send(Err(error)).is_err() {
                    tracing::debug!("the video was closed before it opened");
                }
                None
            }
        };
        Opening {
            ready,
            settled,
            _thread: thread,
        }
    }

    pub fn texture(&self) -> TextureId {
        self.texture
    }

    pub fn info(&self) -> &VideoInfo {
        &self.info
    }

    #[must_use]
    pub fn is_hardware_accelerated(&self) -> bool {
        self.accelerated
    }

    pub fn state(&self) -> PlaybackState {
        self.state
    }

    pub fn position(&self) -> Duration {
        match &self.follow {
            Some(clock) => clock.read().position,
            None => Duration::from_micros(self.clock.now_us().max(0) as u64),
        }
    }

    #[must_use]
    pub fn is_settled(&self) -> bool {
        self.settled
    }

    pub fn follow(&mut self, clock: Option<MediaClock>) {
        if clock == self.follow {
            return;
        }
        if let Some(previous) = self.follow.take() {
            let reached = previous.read().position;
            self.clock.pause();
            self.clock.set(micros(reached));
            if self.state == PlaybackState::Playing && self.feed != Feed::Anchoring {
                self.clock.resume();
            }
        }
        self.follow = clock;
    }

    pub fn play(&mut self) {
        if self.state == PlaybackState::Ended {
            self.seek(Duration::ZERO);
        }
        self.state = PlaybackState::Playing;
        if self.clock.is_running() || self.feed != Feed::Anchoring {
            self.clock.resume();
        }
    }

    pub fn pause(&mut self) {
        if self.state == PlaybackState::Playing {
            self.state = PlaybackState::Paused;
        }
        self.clock.pause();
    }

    pub fn seek(&mut self, position: Duration) {
        let target_us = micros(position);
        self.generation += 1;
        self.settled = false;
        let serial = self.running.readahead.seek(target_us);
        self.running.mailbox.send(Control::Seek {
            target_us,
            generation: self.generation,
            serial,
        });
        self.stashed = None;
        if self.state == PlaybackState::Ended {
            self.state = PlaybackState::Paused;
        }
        self.feed = Feed::Anchoring;
        self.clock.set(target_us);
    }

    pub fn set_looping(&mut self, looping: bool) {
        self.running.mailbox.send(Control::SetLooping(looping));
    }

    pub fn set_speed(&mut self, speed: f32) {
        self.clock.set_speed(f64::from(speed));
    }

    #[must_use]
    pub fn next_due(&self) -> Option<Duration> {
        if self.state != PlaybackState::Playing {
            return None;
        }
        let stashed = self.stashed.as_ref()?;
        let now = self.now();
        if now.rate <= 0.0 {
            return None;
        }
        Some(match now.ahead_us(stashed) {
            Some(ahead) => Duration::from_micros((ahead.max(0) as f64 / now.rate) as u64),
            None => self.info.frame_interval(),
        })
    }

    fn now(&self) -> Now {
        match &self.follow {
            Some(clock) => {
                let reading = clock.read();
                Now {
                    lap: Some(reading.lap),
                    us: micros(reading.position),
                    rate: reading.rate,
                }
            }
            None => Now {
                lap: None,
                us: self.clock.now_us(),
                rate: self.clock.rate(),
            },
        }
    }

    pub fn advance(&mut self, uploads: &Uploads) -> Result<bool> {
        if let Some(message) = &self.fatal {
            return Err(Error::Worker(message.clone()));
        }
        let anchoring = self.feed == Feed::Anchoring;
        if self.state != PlaybackState::Playing && !anchoring {
            return Ok(false);
        }

        let candidate = self.next_due_frame();
        if let Some(message) = &self.fatal {
            return Err(Error::Worker(message.clone()));
        }
        let Some(frame) = candidate else {
            if self.feed == Feed::Draining && self.stashed.is_none() {
                self.state = PlaybackState::Ended;
                self.settled = true;
                self.clock.pause();
            }
            return Ok(false);
        };

        if anchoring {
            match self.state {
                PlaybackState::Playing => self.clock.anchor(frame.pts_us),
                PlaybackState::Paused | PlaybackState::Ended => self.clock.set(frame.pts_us),
            }
            self.feed = Feed::Flowing;
        }
        self.settled = true;
        self.present(uploads, frame)?;
        Ok(true)
    }

    fn next_due_frame(&mut self) -> Option<DecodedFrame> {
        let anchoring = self.feed == Feed::Anchoring;
        let now = (!anchoring).then(|| self.now());
        let mut candidate = None;

        if let Some(frame) = self.stashed.take() {
            if frame.generation != self.generation {
            } else if now.is_none_or(|now| now.is_due(&frame)) {
                candidate = Some(frame);
            } else {
                self.stashed = Some(frame);
                return None;
            }
        }
        if anchoring && candidate.is_some() {
            return candidate;
        }

        while let Some(event) = self.running.mailbox.take() {
            match event {
                Event::Frame(frame) => {
                    if frame.generation != self.generation {
                        continue;
                    }
                    if let Some(now) = now
                        && !now.is_due(&frame)
                    {
                        self.stashed = Some(frame);
                        break;
                    }
                    if let Some(late) = candidate.replace(frame) {
                        tracing::trace!("dropping late frame at {}us", late.pts_us);
                    }
                    if anchoring {
                        break;
                    }
                }
                Event::EndOfStream { generation } => {
                    if generation == self.generation {
                        self.feed = Feed::Draining;
                    }
                }
                Event::Looped if self.follow.is_some() => {}
                Event::Looped => {
                    self.feed = Feed::Anchoring;
                    break;
                }
                Event::Fatal(message) => {
                    self.fatal = Some(message);
                    break;
                }
            }
        }
        candidate
    }

    fn present(&mut self, uploads: &Uploads, frame: DecodedFrame) -> Result<()> {
        tracing::trace!(
            "presenting {}us (clock {}us)",
            frame.pts_us,
            self.clock.now_us()
        );
        match frame.payload {
            Payload::Hw(hw_frame) => {
                let device = self
                    .video_device
                    .as_ref()
                    .ok_or_else(|| Error::Unsupported("GPU frame without a video device".into()))?;
                let external = interop::to_external(hw_frame, device)?;
                unsafe { uploads.submit_video_frame(self.texture, external)? };
            }
            Payload::Sw {
                pixels,
                width,
                height,
            } => {
                if (width, height) != (self.info.width, self.info.height) {
                    tracing::warn!(
                        "skipping frame with changed resolution {width}x{height} \
                         (stream opened at {}x{})",
                        self.info.width,
                        self.info.height
                    );
                    return Ok(());
                }
                uploads.update(self.texture, TextureFormat::Rgba8Premultiplied, &pixels[..])?;
            }
        }
        Ok(())
    }

    /// Ends playback and hands over the texture, which the caller destroys.
    #[must_use]
    pub fn into_texture(self) -> TextureId {
        self.texture
    }
}

impl std::fmt::Debug for VideoPlayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoPlayer")
            .field("texture", &self.texture)
            .field("info", &self.info)
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

fn prepare(
    device: Option<&VideoDeviceHandles>,
    locator: &Locator,
    backend: DecodeBackend,
    wake: Wake,
    interrupt: Interrupt,
) -> Result<Ready> {
    init::ensure()?;
    let demuxer = match locator {
        Locator::File(path) => Demuxer::open(path)?,
        Locator::Remote(remote) => {
            Demuxer::open_remote(remote.url(), remote.headers(), &interrupt)?
        }
    };
    let info = VideoInfo::from_demuxer(&demuxer)?;
    let reach = match locator {
        Locator::File(_) => Reach::LOCAL,
        Locator::Remote(_) => Reach::REMOTE,
    };

    let hw_device = hardware(device, &demuxer, backend)?;
    let decoder = Decoder::open(
        demuxer.decoder(),
        demuxer.stream().codecpar,
        demuxer.time_base(),
        hw_device.as_ref(),
    )?;
    let accelerated = decoder.is_hardware();
    let video_device = device.filter(|_| hw_device.is_some()).cloned();
    match accelerated {
        true => tracing::info!(
            "playing {}x{} via Vulkan Video decode",
            info.width,
            info.height
        ),
        false => tracing::info!("playing {}x{} via software decode", info.width, info.height),
    }

    let readahead = Arc::new(Readahead::start(demuxer, interrupt.clone(), reach)?);
    let mailbox = Arc::new(Mailbox::new(wake));
    let worker = Worker::new(
        Arc::clone(&readahead),
        decoder,
        Arc::clone(&mailbox),
        info.frame_interval(),
    )?;
    let halt = Halt {
        mailbox: Arc::clone(&mailbox),
        interrupt,
    };
    let running = reaper::spawn("rikka-video", halt, move || {
        let _hw_device = hw_device;
        worker.run();
    })?;

    Ok(Ready {
        info,
        accelerated,
        video_device,
        running: Running {
            mailbox,
            readahead,
            _worker: running,
        },
    })
}

fn micros(position: Duration) -> i64 {
    i64::try_from(position.as_micros()).unwrap_or(i64::MAX)
}

fn hardware(
    device: Option<&VideoDeviceHandles>,
    demuxer: &Demuxer,
    backend: DecodeBackend,
) -> Result<Option<HwDevice>> {
    match backend {
        DecodeBackend::Software => Ok(None),
        DecodeBackend::Auto => match device {
            Some(handles) if demuxer.supports_vulkan() => match HwDevice::new(handles) {
                Ok(device) => Ok(Some(device)),
                Err(err) => {
                    tracing::warn!(
                        "failed to initialize Vulkan Video device, using software decode: {err}"
                    );
                    Ok(None)
                }
            },
            _ => Ok(None),
        },
        DecodeBackend::VulkanVideo => {
            let handles = device.ok_or_else(|| {
                Error::Unsupported("Vulkan Video decoding is not available on this device".into())
            })?;
            if !demuxer.supports_vulkan() {
                return Err(Error::Unsupported(
                    "this codec has no Vulkan Video decoder".into(),
                ));
            }
            Ok(Some(HwDevice::new(handles)?))
        }
    }
}
