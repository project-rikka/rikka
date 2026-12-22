use std::collections::VecDeque;
use std::convert::Infallible;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use rikka_gpu::{ExternalVideoFrame, VideoChroma, VideoDepth, VideoFormat};
use rikka_picture::{Feed, FeedDevice};
use rikka_remote_link::{Chain, VideoFrame};
use rikka_remote_wire::{Chroma, Codec, Depth, PictureFormat, PictureFormats, Stream};
use rikka_video::{GpuLiveDecoder, LiveCodec, LiveDecoder};
use rikka_worker::{CommandReceiver, CommandSender, Worker, command_channel};
use tokio::sync::mpsc::UnboundedSender;
use viewer_pacing::Smoother;

use crate::session::display::DisplayClock;

const THREAD: &str = "rikka-remote-viewer-picture";
const DEVICE_PATIENCE: Duration = Duration::from_secs(5);
const MOST_QUEUED_FRAMES: usize = 3;
const DECODING_SMOOTHING: u32 = 8;
const TICKS_PER_MICROSECOND: u32 = 16;
const MILLIHERTZ: f64 = 1000.0;
const SLOWEST_MHZ: u32 = 1000;

#[derive(Debug, thiserror::Error)]
pub(crate) enum VideoError {
    #[error("cannot start the picture thread: {0}")]
    Thread(#[from] std::io::Error),
    #[error("the picture thread stopped before it began")]
    Exited,
}

impl From<rikka_worker::Error<Infallible>> for VideoError {
    fn from(error: rikka_worker::Error<Infallible>) -> VideoError {
        match error {
            rikka_worker::Error::Spawn(error) => VideoError::Thread(error),
            rikka_worker::Error::Startup(never) => match never {},
            rikka_worker::Error::Exited => VideoError::Exited,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Undecoded {
    pub(crate) stream: u16,
    pub(crate) frame: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Playing {
    pub(crate) decoding_us: u32,
    pub(crate) holding_us: u32,
}

enum Picture {
    Stream(Stream),
    Frame { frame: VideoFrame, arrived: Instant },
    Stop,
}

#[derive(Debug, Default)]
struct Load {
    queued: AtomicUsize,
    decoding_ticks: AtomicU32,
    holding_us: AtomicU32,
}

impl Load {
    fn decoded(&self, took: Duration) {
        let sample = took
            .as_micros()
            .saturating_mul(u128::from(TICKS_PER_MICROSECOND))
            .min(u128::from(u32::MAX)) as u32;
        let known = self.decoding_ticks.load(Ordering::Relaxed);
        let smoothed = match known {
            0 => sample.max(1),
            known => {
                let moved = (i64::from(sample) - i64::from(known)) / i64::from(DECODING_SMOOTHING);
                (i64::from(known) + moved).max(1) as u32
            }
        };
        self.decoding_ticks.store(smoothed, Ordering::Relaxed);
    }

    fn held(&self, hold: Duration) {
        self.holding_us
            .store(hold.as_micros() as u32, Ordering::Relaxed);
    }
}

pub(crate) struct VideoWorker {
    worker: Worker<CommandSender<Picture>>,
    load: Arc<Load>,
}

impl VideoWorker {
    pub(crate) fn start(
        feed: Feed,
        clock: DisplayClock,
        failures: UnboundedSender<Undecoded>,
    ) -> Result<VideoWorker, VideoError> {
        let (pictures, received) = command_channel(|| Picture::Stop)?;
        let load = Arc::new(Load::default());
        let player = Player {
            feed,
            clock,
            load: Arc::clone(&load),
            failures,
            decoding: None,
            shown: Chain::new(),
            smoother: Smoother::new(Instant::now()),
            interval: Duration::ZERO,
            ready: VecDeque::new(),
        };
        let worker = Worker::spawn(THREAD, pictures, move || {
            Ok::<_, Infallible>(move || player.run(&received))
        })?;
        Ok(VideoWorker { worker, load })
    }

    pub(crate) fn begin_stream(&self, stream: Stream) {
        self.send(Picture::Stream(stream));
    }

    pub(crate) fn has_room(&self) -> bool {
        self.load.queued.load(Ordering::Acquire) < MOST_QUEUED_FRAMES
    }

    pub(crate) fn playing(&self) -> Playing {
        Playing {
            decoding_us: self.load.decoding_ticks.load(Ordering::Relaxed) / TICKS_PER_MICROSECOND,
            holding_us: self.load.holding_us.load(Ordering::Relaxed),
        }
    }

    pub(crate) fn push(&self, frame: VideoFrame) {
        self.load.queued.fetch_add(1, Ordering::AcqRel);
        self.send(Picture::Frame {
            frame,
            arrived: Instant::now(),
        });
    }

    fn send(&self, picture: Picture) {
        if let Err(error) = self.worker.handle().send(picture) {
            tracing::debug!("the picture thread is gone: {error}");
        }
    }
}

enum Decoding {
    Gpu(GpuLiveDecoder),
    Cpu(LiveDecoder),
}

enum Decoded {
    Gpu(ExternalVideoFrame),
    Cpu(Vec<u8>),
}

struct Ready {
    at: Instant,
    width: u32,
    height: u32,
    picture: Decoded,
}

struct Gone;

struct Player {
    feed: Feed,
    clock: DisplayClock,
    load: Arc<Load>,
    failures: UnboundedSender<Undecoded>,
    decoding: Option<Decoding>,
    shown: Chain,
    smoother: Smoother,
    interval: Duration,
    ready: VecDeque<Ready>,
}

impl Player {
    fn run(mut self, pictures: &CommandReceiver<Picture>) {
        loop {
            for picture in pictures.drain() {
                let handled = match picture {
                    Picture::Stream(stream) => self.begin(&stream),
                    Picture::Frame { frame, arrived } => self.frame(&frame, arrived),
                    Picture::Stop => return,
                };
                if let Err(Gone) = handled {
                    return;
                }
                self.show_due();
            }
            self.show_due();
            let waited = match self.ready.front() {
                Some(next) => {
                    pictures.wait_timeout(next.at.saturating_duration_since(Instant::now()))
                }
                None => pictures.wait(),
            };
            if let Err(error) = waited {
                tracing::warn!("the pictures stopped: {error}");
                return;
            }
        }
    }

    fn begin(&mut self, stream: &Stream) -> Result<(), Gone> {
        self.interval =
            Duration::from_secs_f64(MILLIHERTZ / f64::from(stream.frame_rate_mhz.max(SLOWEST_MHZ)));
        self.decoding = open(&self.feed, stream.codec);
        match self.decoding {
            Some(_) => Ok(()),
            None => self.fail(stream.stream, 0),
        }
    }

    fn frame(&mut self, frame: &VideoFrame, arrived: Instant) -> Result<(), Gone> {
        self.load.queued.fetch_sub(1, Ordering::AcqRel);
        let Some(decoder) = &mut self.decoding else {
            return Ok(());
        };
        if !self.shown.decodable(frame) {
            return Ok(());
        }
        let started = Instant::now();
        let decoded = match decode(decoder, frame) {
            Ok(decoded) => decoded,
            Err(error) => {
                tracing::warn!(frame = frame.frame, "cannot decode a frame: {error}");
                return self.fail(frame.stream, frame.frame);
            }
        };
        self.load.decoded(started.elapsed());
        self.shown.decoded(frame);
        let at = match frame.flags.repeat {
            true => {
                self.ready.clear();
                arrived
            }
            false => {
                self.smoother
                    .show_at(frame.capture_us, arrived, self.interval, self.clock.latch())
            }
        };
        self.load.held(self.smoother.hold());
        self.ready
            .extend(decoded.into_iter().map(|(width, height, picture)| Ready {
                at,
                width,
                height,
                picture,
            }));
        Ok(())
    }

    fn show_due(&mut self) {
        let now = Instant::now();
        let mut due = None;
        while self.ready.front().is_some_and(|next| next.at <= now) {
            due = self.ready.pop_front();
        }
        let Some(Ready {
            width,
            height,
            picture,
            ..
        }) = due
        else {
            return;
        };
        match picture {
            Decoded::Gpu(frame) => self.feed.show_video(width, height, frame),
            Decoded::Cpu(rgba) => self.feed.show(width, height, rgba),
        }
    }

    fn fail(&self, stream: u16, frame: u32) -> Result<(), Gone> {
        self.failures
            .send(Undecoded { stream, frame })
            .map_err(|_| Gone)
    }
}

fn decode(
    decoder: &mut Decoding,
    frame: &VideoFrame,
) -> rikka_video::Result<Vec<(u32, u32, Decoded)>> {
    Ok(match decoder {
        Decoding::Gpu(decoder) => decoder
            .decode(&frame.data)?
            .into_iter()
            .map(|decoded| (decoded.width, decoded.height, Decoded::Gpu(decoded.frame)))
            .collect(),
        Decoding::Cpu(decoder) => decoder
            .decode(&frame.data, None)?
            .into_iter()
            .map(|picture| (picture.width, picture.height, Decoded::Cpu(picture.rgba)))
            .collect(),
    })
}

pub(crate) fn gpu_formats(device: Option<&FeedDevice>, codec: Codec) -> PictureFormats {
    let Some(FeedDevice::Video(handles)) = device else {
        return PictureFormats::default();
    };
    PictureFormat::ALL
        .iter()
        .copied()
        .filter(|format| GpuLiveDecoder::supports(handles, live(codec), video_format(*format)))
        .collect()
}

fn video_format(format: PictureFormat) -> VideoFormat {
    VideoFormat {
        chroma: match format.chroma {
            Chroma::Yuv420 => VideoChroma::Yuv420,
            Chroma::Yuv444 => VideoChroma::Yuv444,
        },
        depth: match format.depth {
            Depth::Eight => VideoDepth::Eight,
            Depth::Ten => VideoDepth::Ten,
        },
    }
}

fn live(codec: Codec) -> LiveCodec {
    match codec {
        Codec::H264 => LiveCodec::H264,
        Codec::H265 => LiveCodec::Hevc,
        Codec::Av1 => LiveCodec::Av1,
    }
}

fn open(feed: &Feed, codec: Codec) -> Option<Decoding> {
    if let Some(FeedDevice::Video(handles)) = feed.wait_for_device(DEVICE_PATIENCE) {
        match GpuLiveDecoder::open(live(codec), &handles) {
            Ok(decoder) => {
                tracing::info!(decoder = decoder.name(), "decoding on the GPU");
                return Some(Decoding::Gpu(decoder));
            }
            Err(error) => tracing::warn!("cannot decode {codec:?} on the GPU: {error}"),
        }
    }
    match LiveDecoder::open(live(codec)) {
        Ok(decoder) => {
            tracing::info!(decoder = decoder.name(), "decoding in software");
            Some(Decoding::Cpu(decoder))
        }
        Err(error) => {
            tracing::error!("cannot decode {codec:?}: {error}");
            None
        }
    }
}
