use std::sync::Arc;
use std::time::Instant;

use rikka_app::prelude::*;
use rikka_ui::{Element, Layout};
use social_lightbox::Frames;

pub fn animated(frames: Arc<Frames>, fit: ImageFit) -> Element {
    Element::new(Animated { frames, fit })
}

struct Animated {
    frames: Arc<Frames>,
    fit: ImageFit,
}

impl Widget for Animated {
    type State = Option<Instant>;

    fn layout(&self) -> Layout {
        Layout::DEFAULT
    }

    fn paint(&self, started: &mut Option<Instant>, ctx: &mut PaintCtx<'_>) {
        let rect = fitted(ctx.bounds(), self.frames.size, self.fit);
        self.frames.paint(started, rect, ctx);
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.frames, &other.frames) && self.fit == other.fit
    }
}

fn fitted(bounds: Rect, natural: Size, fit: ImageFit) -> Rect {
    if natural.width <= 0.0 || natural.height <= 0.0 {
        return bounds;
    }
    let across = bounds.width() / natural.width;
    let down = bounds.height() / natural.height;
    let scale = match fit {
        ImageFit::Cover => across.max(down),
        _ => across.min(down),
    };
    Rect::from_center(
        bounds.center(),
        Size::new(natural.width * scale, natural.height * scale),
    )
}
