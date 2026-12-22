use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};

use rikka_gpu::{VideoChroma, VideoDepth, VideoFormat};
use rikka_sync::{Mutex, MutexGuard};
use rikka_vulkan_video::{Codec, Encoder};

use crate::media::MediaError;

const APP: &str = "rikka-remote";
const BUILDER_THREAD: &str = "rikka-remote-gpu";
const PREFERENCE: [Codec; 2] = [Codec::H265, Codec::H264];
const FORMATS: [VideoFormat; 4] = [
    VideoFormat {
        chroma: VideoChroma::Yuv444,
        depth: VideoDepth::Ten,
    },
    VideoFormat {
        chroma: VideoChroma::Yuv444,
        depth: VideoDepth::Eight,
    },
    VideoFormat {
        chroma: VideoChroma::Yuv420,
        depth: VideoDepth::Ten,
    },
    VideoFormat {
        chroma: VideoChroma::Yuv420,
        depth: VideoDepth::Eight,
    },
];

static BUILDER: OnceLock<Sender<Order>> = OnceLock::new();
static DEVICE: Mutex<Option<rikka_gpu::Gpu>> = Mutex::new(None);
static ENCODABLE: OnceLock<Vec<Encodable>> = OnceLock::new();

struct Order(SyncSender<rikka_gpu::Result<rikka_gpu::Gpu>>);

pub(crate) fn reserve_priority() -> std::io::Result<()> {
    let (orders, received) = channel();
    std::thread::Builder::new()
        .name(BUILDER_THREAD.to_owned())
        .spawn(move || build_on_order(&received))?;
    if BUILDER.set(orders).is_err() {
        tracing::debug!("the GPU builder already runs");
    }
    Ok(())
}

fn build_on_order(orders: &Receiver<Order>) {
    while let Ok(Order(reply)) = orders.recv() {
        let built = build();
        let done = built.is_ok();
        if reply.send(built).is_err() {
            tracing::debug!("nobody waits for the GPU any more");
        } else if done {
            return;
        }
    }
}

fn build() -> rikka_gpu::Result<rikka_gpu::Gpu> {
    rikka_gpu::Gpu::builder()
        .app_name(APP)
        .compute_support()
        .video_encode()
        .latency_critical()
        .build()
}

fn build_privileged() -> rikka_gpu::Result<rikka_gpu::Gpu> {
    let (reply, built) = sync_channel(1);
    let ordered = BUILDER
        .get()
        .is_some_and(|orders| orders.send(Order(reply)).is_ok());
    match ordered.then(|| built.recv()) {
        Some(Ok(built)) => built,
        Some(Err(_)) | None => build(),
    }
}

pub(crate) struct Gpu(MutexGuard<'static, Option<rikka_gpu::Gpu>>);

impl Gpu {
    pub(crate) fn lock() -> Result<Gpu, MediaError> {
        let mut held = DEVICE.lock();
        if held.is_none() {
            *held = Some(build_privileged().map_err(MediaError::Gpu)?);
        }
        Ok(Gpu(held))
    }

    pub(crate) fn device(&self) -> &rikka_gpu::Gpu {
        self.0
            .as_ref()
            .expect("the device is built when the lock is taken")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Encodable {
    pub(crate) codec: Codec,
    pub(crate) formats: Vec<VideoFormat>,
}

pub(crate) fn encodable() -> Result<Vec<Encodable>, MediaError> {
    if let Some(found) = ENCODABLE.get() {
        return Ok(found.clone());
    }
    let gpu = Gpu::lock()?;
    let found: Vec<Encodable> = PREFERENCE
        .into_iter()
        .map(|codec| Encodable {
            codec,
            formats: FORMATS
                .into_iter()
                .filter(|format| Encoder::supports(gpu.device(), codec, *format))
                .collect(),
        })
        .filter(|encodable| !encodable.formats.is_empty())
        .collect();
    tracing::info!(?found, "what this desktop encodes with Vulkan Video");
    Ok(ENCODABLE.get_or_init(|| found).clone())
}
