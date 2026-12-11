use glam::Vec2;

use crate::display::Fit;

const KEY_STEPS: f32 = 10_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub scale: Vec2,
    pub offset: Vec2,
}

impl Framing {
    pub const WHOLE: Self = Self {
        scale: Vec2::ONE,
        offset: Vec2::ZERO,
    };

    #[must_use]
    pub fn new(fit: Fit, source_aspect: f32, surface_aspect: f32) -> Self {
        let usable = |aspect: f32| aspect.is_finite() && aspect > 0.0;
        if fit == Fit::Stretch || !usable(source_aspect) || !usable(surface_aspect) {
            return Self::WHOLE;
        }
        let wider = source_aspect > surface_aspect;
        let ratio = source_aspect / surface_aspect;
        let scale = match (fit, wider) {
            (Fit::Fit, true) => Vec2::new(1.0, ratio),
            (Fit::Fit, false) => Vec2::new(1.0 / ratio, 1.0),
            (Fit::Fill, true) => Vec2::new(1.0 / ratio, 1.0),
            (Fit::Fill, false) => Vec2::new(1.0, ratio),
            (Fit::Stretch, _) => Vec2::ONE,
        };
        Self {
            scale,
            offset: (Vec2::ONE - scale) * 0.5,
        }
    }

    #[must_use]
    pub fn key(&self) -> [i32; 4] {
        [self.scale.x, self.scale.y, self.offset.x, self.offset.y]
            .map(|value| (value * KEY_STEPS).round() as i32)
    }

    #[must_use]
    pub fn source_at(&self, surface: Vec2) -> Vec2 {
        surface * self.scale + self.offset
    }
}
