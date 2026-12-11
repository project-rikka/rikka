use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rikka_gpu::{Pixels, TextureFormat, TextureId, Uploads};
use rikka_types::PixelSize;

use super::footage::{Footage, FrameState};
use crate::read::VideoInfo;

const PREFETCH: Duration = Duration::from_millis(250);
const KEPT_BEHIND: usize = 2;
const KEPT_BEYOND: usize = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Still,
    Playing,
}

impl Pace {
    fn ahead(self) -> Duration {
        match self {
            Self::Still => Duration::ZERO,
            Self::Playing => PREFETCH,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureFrame {
    pub texture: TextureId,
    pub size: PixelSize,
    pub pts: Duration,
}

struct Decoded {
    pts: Duration,
    size: PixelSize,
    rgba: Box<[u8]>,
}

#[derive(Clone)]
struct Rgba(Arc<Decoded>);

struct Held {
    frame: Rgba,
    texture: TextureId,
}

impl Held {
    fn shown(&self) -> TextureFrame {
        TextureFrame {
            texture: self.texture,
            size: self.frame.0.size,
            pts: self.frame.0.pts,
        }
    }
}

pub struct VideoTexture {
    footage: Footage<Rgba>,
    uploads: Uploads,
    format: TextureFormat,
    held: Option<Held>,
    starving: Arc<AtomicBool>,
    failure: Option<String>,
}

impl VideoTexture {
    pub fn open(path: impl AsRef<Path>, uploads: Uploads, format: TextureFormat) -> Self {
        let footage = Footage::open(path, |frame| {
            Some(Rgba(Arc::new(Decoded {
                pts: frame.pts,
                size: PixelSize::new(frame.width, frame.height),
                rgba: frame.rgba.into(),
            })))
        });
        footage.keep(KEPT_BEHIND, KEPT_BEYOND);
        Self {
            footage,
            uploads,
            format,
            held: None,
            starving: Arc::new(AtomicBool::new(false)),
            failure: None,
        }
    }

    pub fn on_ready(&self, wake: impl Fn() + Send + Sync + 'static) {
        let starving = Arc::clone(&self.starving);
        self.footage.on_ready(move || {
            if starving.swap(false, Ordering::AcqRel) {
                wake();
            }
        });
    }

    pub fn info(&self) -> Option<VideoInfo> {
        self.footage.info()
    }

    pub fn failure(&self) -> Option<String> {
        self.failure.clone().or_else(|| self.footage.failure())
    }

    pub fn fit(&mut self, within: Option<PixelSize>) {
        self.footage
            .fit(within.map(|size| (size.width, size.height)));
    }

    pub fn show(&mut self, at: Duration, pace: Pace) -> FrameState<TextureFrame> {
        if self.failure.is_some() {
            return FrameState::Offline;
        }
        self.footage.want(at, pace.ahead());
        self.starving.store(true, Ordering::Release);
        let shown = match self.footage.frame(at) {
            FrameState::Exact(frame) => self
                .upload(&frame)
                .map_or(FrameState::Offline, FrameState::Exact),
            FrameState::Near(frame) => self
                .upload(&frame)
                .map_or(FrameState::Offline, FrameState::Near),
            FrameState::Waiting => FrameState::Waiting,
            FrameState::Offline => FrameState::Offline,
        };
        if shown.is_final() {
            self.starving.store(false, Ordering::Release);
        }
        shown
    }

    fn upload(&mut self, frame: &Rgba) -> Option<TextureFrame> {
        if let Some(held) = &self.held
            && Arc::ptr_eq(&held.frame.0, &frame.0)
        {
            return Some(held.shown());
        }
        let decoded = &frame.0;
        let pixels = Pixels::new(
            decoded.size.width,
            decoded.size.height,
            self.format,
            decoded.rgba.to_vec(),
        );
        let reused = self
            .held
            .as_ref()
            .filter(|held| held.frame.0.size == decoded.size)
            .map(|held| held.texture);
        let written = match reused {
            Some(texture) => self
                .uploads
                .update_region(texture, [0, 0], pixels)
                .map(|()| texture),
            None => self.uploads.create(pixels),
        };
        let texture = match written {
            Ok(texture) => texture,
            Err(error) => {
                tracing::warn!("failed to upload a video frame: {error}");
                self.failure = Some(error.to_string());
                return None;
            }
        };
        if let Some(replaced) = self.held.take()
            && replaced.texture != texture
        {
            self.uploads.destroy(replaced.texture);
        }
        let held = Held {
            frame: frame.clone(),
            texture,
        };
        let shown = held.shown();
        self.held = Some(held);
        Some(shown)
    }
}

impl Drop for VideoTexture {
    fn drop(&mut self) {
        if let Some(held) = self.held.take() {
            self.uploads.destroy(held.texture);
        }
    }
}

impl std::fmt::Debug for VideoTexture {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VideoTexture")
            .field("footage", &self.footage)
            .field("format", &self.format)
            .field("shown", &self.held.as_ref().map(Held::shown))
            .field("failure", &self.failure)
            .finish_non_exhaustive()
    }
}
