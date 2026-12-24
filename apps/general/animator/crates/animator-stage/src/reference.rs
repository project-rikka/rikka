use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use animator_cast::{SharedClock, with_clock};
use rikka_gpu::{TextureFormat, TextureId};
use rikka_renderer::{Renderer, Uploads};
use rikka_sync::Mutex;
use rikka_types::{PixelSize, Rect, saturating_seconds};
use rikka_ui::{Offscreen, OffscreenBuild, OffscreenRender};
use rikka_video::{Pace, TextureFrame};

use crate::videos::{VideoWake, Videos};

const FIT_STEP: u32 = 128;

#[derive(Clone, Debug, PartialEq)]
pub struct Traced {
    pub path: PathBuf,
    pub start: f64,
}

#[derive(Debug, Default)]
struct Overlay {
    traced: Option<Traced>,
    shown: bool,
    picture: Option<TextureFrame>,
}

#[derive(Clone)]
pub struct ReferenceOverlay {
    offscreen: Offscreen,
    shared: Arc<Mutex<Overlay>>,
}

impl ReferenceOverlay {
    #[must_use]
    pub fn new(clock: SharedClock, wake: VideoWake) -> Self {
        let shared = Arc::new(Mutex::new(Overlay::default()));
        let rendering = Arc::clone(&shared);
        let offscreen = Offscreen::new(move || {
            OverlayRender::new(
                Arc::clone(&rendering),
                Arc::clone(&clock),
                Arc::clone(&wake),
            )
        });
        Self { offscreen, shared }
    }

    pub fn trace(&self, traced: Traced) {
        self.shared.lock().traced = Some(traced);
    }

    pub fn set_shown(&self, shown: bool) {
        self.shared.lock().shown = shown;
    }

    #[must_use]
    pub fn picture(&self, frame: Rect, width: u32, height: u32) -> Option<(TextureId, PixelSize)> {
        let _ = self.offscreen.drawn_at(frame, width, height);
        let picture = self.shared.lock().picture?;
        Some((picture.texture, picture.size))
    }
}

impl PartialEq for ReferenceOverlay {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }
}

impl std::fmt::Debug for ReferenceOverlay {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ReferenceOverlay")
            .field("offscreen", &self.offscreen)
            .field("overlay", &*self.shared.lock())
            .finish()
    }
}

struct OverlayRender {
    shared: Arc<Mutex<Overlay>>,
    clock: SharedClock,
    wake: VideoWake,
    videos: Videos,
    changed: Option<TextureId>,
}

impl OverlayRender {
    fn new(shared: Arc<Mutex<Overlay>>, clock: SharedClock, wake: VideoWake) -> Self {
        let mut videos = Videos::new(TextureFormat::Rgba8Premultiplied);
        videos.wake_with(Arc::clone(&wake));
        Self {
            shared,
            clock,
            wake,
            videos,
            changed: None,
        }
    }

    fn picture_at(
        &mut self,
        uploads: &Uploads,
        traced: &Traced,
        bounds: PixelSize,
    ) -> Option<TextureFrame> {
        let now = Instant::now();
        let (time, running) =
            with_clock(&self.clock, |clock| (clock.time(now), clock.is_running()));
        let local = f64::from(time) - traced.start;
        let ended = || {
            self.videos
                .info(&traced.path)
                .and_then(|info| info.duration)
                .is_some_and(|duration| local >= duration.as_secs_f64())
        };
        if local < 0.0 || ended() {
            self.videos.hold(&traced.path);
            return None;
        }
        let pace = match running {
            true => Pace::Playing,
            false => Pace::Still,
        };
        let fit = PixelSize::new(
            bounds.width.div_ceil(FIT_STEP) * FIT_STEP,
            bounds.height.div_ceil(FIT_STEP) * FIT_STEP,
        );
        let at = saturating_seconds(local);
        let shown = self
            .videos
            .frame(uploads, &traced.path, at, pace, Some(fit));
        shown.shown().copied()
    }
}

impl OffscreenRender for OverlayRender {
    fn build(&mut self, build: OffscreenBuild<'_>) {
        self.changed = None;
        let (traced, shown, before) = {
            let overlay = self.shared.lock();
            (overlay.traced.clone(), overlay.shown, overlay.picture)
        };
        self.videos.begin();
        let picture = match (&traced, shown) {
            (Some(traced), true) => self.picture_at(
                build.uploads,
                traced,
                PixelSize::new(build.width, build.height),
            ),
            (Some(traced), false) => {
                self.videos.hold(&traced.path);
                before
            }
            (None, _) => None,
        };
        self.videos.end();
        if picture == before {
            return;
        }
        self.shared.lock().picture = picture;
        let moved = picture.map(|picture| picture.texture) != before.map(|before| before.texture);
        if moved {
            (self.wake)();
        }
        self.changed = picture.map(|picture| picture.texture);
    }

    fn record(&mut self, _renderer: &mut Renderer) -> Option<TextureId> {
        self.changed.take()
    }
}
