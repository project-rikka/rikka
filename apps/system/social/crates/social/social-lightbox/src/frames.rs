use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_app::prelude::*;

const MOST_FRAMES: usize = 240;
const MOST_BYTES: usize = 64 << 20;
const SHORTEST_DELAY: Duration = Duration::from_millis(20);

#[derive(Clone, Debug)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub pixels: Arc<[u8]>,
    pub delay: Duration,
}

impl Still {
    #[must_use]
    pub fn source(&self) -> ImageSource {
        ImageSource::Rgba {
            width: self.width,
            height: self.height,
            pixels: Arc::clone(&self.pixels),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Frames {
    pub shown: Vec<Still>,
    pub size: Size,
}

impl Frames {
    pub fn decode(bytes: &[u8], width: u32, height: u32) -> rikka_image::Result<Frames> {
        let animation = rikka_image::read(bytes).animation()?;
        let size = animation.size();
        let mut shown = Vec::new();
        let mut spent = 0usize;
        for frame in animation.into_frames().into_iter().take(MOST_FRAMES) {
            let delay = frame.delay().max(SHORTEST_DELAY);
            let still = frame.into_image().thumbnail(width.max(1), height.max(1))?;
            let (wide, tall) = still.dimensions();
            let pixels: Arc<[u8]> = Arc::from(still.into_rgba8());
            spent += pixels.len();
            shown.push(Still {
                width: wide,
                height: tall,
                pixels,
                delay,
            });
            if spent > MOST_BYTES {
                break;
            }
        }
        Ok(Frames { shown, size })
    }

    pub fn paint(&self, started: &mut Option<Instant>, rect: Rect, ctx: &mut PaintCtx<'_>) {
        let now = ctx.now();
        let began = *started.get_or_insert(now);
        let (index, left) = self.at(now.saturating_duration_since(began));
        if let Some(still) = self.shown.get(index) {
            ctx.draw_image(rect, still.source());
        }
        if left != Duration::MAX {
            ctx.wake_at(now + left);
        }
    }

    fn length(&self) -> Duration {
        self.shown.iter().map(|still| still.delay).sum()
    }

    fn at(&self, elapsed: Duration) -> (usize, Duration) {
        let length = self.length();
        if length.is_zero() || self.shown.len() < 2 {
            return (0, Duration::MAX);
        }
        let mut into = Duration::from_nanos((elapsed.as_nanos() % length.as_nanos()) as u64);
        for (index, still) in self.shown.iter().enumerate() {
            if into < still.delay {
                return (index, still.delay - into);
            }
            into -= still.delay;
        }
        (0, self.shown[0].delay)
    }
}
