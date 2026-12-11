use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rikka_gpu::TextureFormat;
use rikka_renderer::Uploads;
use rikka_types::PixelSize;
use rikka_video::{FrameState, Pace, TextureFrame, VideoInfo, VideoTexture};
use rustc_hash::FxHashMap;

pub type VideoWake = Arc<dyn Fn() + Send + Sync>;

struct Playing {
    video: VideoTexture,
    used: bool,
}

pub struct Videos {
    format: TextureFormat,
    wake: Option<VideoWake>,
    playing: FxHashMap<PathBuf, Playing>,
    retiring: Vec<VideoTexture>,
}

impl Videos {
    #[must_use]
    pub fn new(format: TextureFormat) -> Self {
        Self {
            format,
            wake: None,
            playing: FxHashMap::default(),
            retiring: Vec::new(),
        }
    }

    pub fn wake_with(&mut self, wake: VideoWake) {
        for playing in self.playing.values() {
            let wake = Arc::clone(&wake);
            playing.video.on_ready(move || wake());
        }
        self.wake = Some(wake);
    }

    pub fn begin(&mut self) {
        self.retiring.clear();
        for playing in self.playing.values_mut() {
            playing.used = false;
        }
    }

    pub fn frame(
        &mut self,
        uploads: &Uploads,
        path: &Path,
        at: Duration,
        pace: Pace,
        fit: Option<PixelSize>,
    ) -> FrameState<TextureFrame> {
        let playing = self.playing(uploads, path);
        playing.video.fit(fit);
        playing.video.show(at, pace)
    }

    pub fn hold(&mut self, path: &Path) {
        if let Some(playing) = self.playing.get_mut(path) {
            playing.used = true;
        }
    }

    #[must_use]
    pub fn info(&self, path: &Path) -> Option<VideoInfo> {
        self.playing.get(path)?.video.info()
    }

    #[must_use]
    pub fn failure(&self, path: &Path) -> Option<String> {
        self.playing.get(path)?.video.failure()
    }

    pub fn end(&mut self) {
        let unused: Vec<PathBuf> = self
            .playing
            .iter()
            .filter(|(_, playing)| !playing.used)
            .map(|(path, _)| path.clone())
            .collect();
        for path in unused {
            if let Some(playing) = self.playing.remove(&path) {
                self.retiring.push(playing.video);
            }
        }
    }

    fn playing(&mut self, uploads: &Uploads, path: &Path) -> &mut Playing {
        let format = self.format;
        let wake = self.wake.clone();
        let playing = self.playing.entry(path.to_path_buf()).or_insert_with(|| {
            let video = VideoTexture::open(path, uploads.clone(), format);
            if let Some(wake) = wake {
                video.on_ready(move || wake());
            }
            Playing { video, used: true }
        });
        playing.used = true;
        playing
    }
}

impl std::fmt::Debug for Videos {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Videos")
            .field("format", &self.format)
            .field("playing", &self.playing.keys().collect::<Vec<_>>())
            .field("retiring", &self.retiring.len())
            .finish_non_exhaustive()
    }
}
