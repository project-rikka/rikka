use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

use rikka_gpu::{VideoChroma, VideoDepth, VideoFormat};
use rikka_sync::{Mutex, MutexGuard};
use rikka_vulkan_video::{Codec, Encoder};

use crate::media::MediaError;

const APP: &str = "rikka-remote";
const KEEPER_THREAD: &str = "rikka-remote-gpu";
const UNUSED_KEPT: Duration = Duration::from_secs(30);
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

static KEEPER: OnceLock<Sender<Order>> = OnceLock::new();
static DEVICE: Mutex<Option<rikka_gpu::Gpu>> = Mutex::new(None);
static ENCODABLE: OnceLock<Vec<Encodable>> = OnceLock::new();

enum Order {
    Build(SyncSender<rikka_gpu::Result<rikka_gpu::Gpu>>),
    Released,
}

pub(crate) fn keep_gpu() -> std::io::Result<()> {
    let (orders, received) = channel();
    std::thread::Builder::new()
        .name(KEEPER_THREAD.to_owned())
        .spawn(move || keep(&received))?;
    if KEEPER.set(orders).is_err() {
        tracing::debug!("the GPU keeper already runs");
    }
    Ok(())
}

fn keep(orders: &Receiver<Order>) {
    let mut unused = false;
    loop {
        let order = match unused {
            true => orders.recv_timeout(UNUSED_KEPT),
            false => orders.recv().map_err(RecvTimeoutError::from),
        };
        unused = match order {
            Ok(Order::Build(reply)) => {
                if reply.send(build()).is_err() {
                    tracing::debug!("nobody waits for the GPU any more");
                }
                false
            }
            Ok(Order::Released) => true,
            Err(RecvTimeoutError::Timeout) => {
                close_unused();
                false
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
    }
}

fn close_unused() {
    let Some(mut held) = DEVICE.try_lock() else {
        return;
    };
    if held.take().is_some() {
        tracing::info!("closed the unused GPU device");
    }
    drop(held);
    rikka_heap::return_free_memory();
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
    let ordered = KEEPER
        .get()
        .is_some_and(|orders| orders.send(Order::Build(reply)).is_ok());
    match ordered.then(|| built.recv()) {
        Some(Ok(built)) => built,
        Some(Err(_)) | None => build(),
    }
}

pub(crate) struct Gpu(MutexGuard<'static, Option<rikka_gpu::Gpu>>);

impl Drop for Gpu {
    fn drop(&mut self) {
        let released = KEEPER
            .get()
            .is_some_and(|orders| orders.send(Order::Released).is_ok());
        if !released {
            tracing::debug!("nobody closes the GPU device once it is unused");
        }
    }
}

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
