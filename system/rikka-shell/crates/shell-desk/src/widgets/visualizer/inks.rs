use std::f32::consts::PI;

use desk_layout::visualizer::{Direction, Paint, Swatch};
use rikka_types::{Color, Gradient};
use rikka_ui::{Ink, PaintCtx, motion};

const SAMPLES: usize = 5;
const _: () = assert!(SAMPLES <= Gradient::MAX_STOPS);
const STOPS: usize = 8;
const THEME_LIFT: f32 = 0.4;
const RAINBOW_SPAN: f32 = 0.8;
const RAINBOW_SATURATION: f32 = 0.62;
const RAINBOW_VALUE: f32 = 0.97;

pub(super) const UPWARD: f32 = 0.0;
pub(super) const DOWNWARD: f32 = PI;

pub(super) struct Inks {
    stops: [Color; STOPS],
    direction: Direction,
}

impl Inks {
    pub(super) fn resolve(
        paint: Paint,
        colors: &[Swatch],
        direction: Direction,
        drift: f32,
        ctx: &mut PaintCtx<'_>,
    ) -> Inks {
        let palette = ctx.palette();
        let theme = [palette.accent, palette.accent.mix(palette.text, THEME_LIFT)];
        let stops = std::array::from_fn(|index| {
            let along = index as f32 / (STOPS - 1) as f32;
            let wanted = match paint {
                Paint::Theme => blend(theme.len(), |at| theme[at], along),
                Paint::Solid => colors
                    .first()
                    .map_or(palette.accent, |swatch| swatch.color()),
                Paint::Gradient => blend(colors.len(), |at| colors[at].color(), along),
                Paint::Rainbow => Color::from_hsv(
                    drift + along * RAINBOW_SPAN,
                    RAINBOW_SATURATION,
                    RAINBOW_VALUE,
                ),
            };
            ctx.animate_curve(("ink", index), wanted, motion::COLOR)
        });
        Inks { stops, direction }
    }

    pub(super) fn at(&self, along: f32) -> Color {
        blend(STOPS, |at| self.stops[at], along)
    }

    pub(super) fn solid(&self, place: f32, level: f32) -> Color {
        match self.direction {
            Direction::Height => self.at(level),
            Direction::Frequency => self.at(place),
        }
    }

    pub(super) fn rising(&self, place: f32, top: f32, angle: f32) -> Ink {
        self.column(place, top, angle, (1.0, 1.0))
    }

    pub(super) fn column(&self, place: f32, top: f32, angle: f32, alphas: (f32, f32)) -> Ink {
        let (from, to) = alphas;
        sampled(
            angle,
            std::array::from_fn(|index| {
                let along = index as f32 / (SAMPLES - 1) as f32;
                self.solid(place, top * along)
                    .scale_alpha(from + (to - from) * along)
            }),
        )
    }

    pub(super) fn mirrored(&self, place: f32, top: f32) -> Ink {
        sampled(
            UPWARD,
            std::array::from_fn(|index| {
                let along = index as f32 / (SAMPLES - 1) as f32;
                self.solid(place, top * (1.0 - 2.0 * along).abs())
            }),
        )
    }
}

fn blend(count: usize, stop: impl Fn(usize) -> Color, along: f32) -> Color {
    match count {
        0 => Color::TRANSPARENT,
        1 => stop(0),
        _ => {
            let scaled = along.clamp(0.0, 1.0) * (count - 1) as f32;
            let below = (scaled.floor() as usize).min(count - 2);
            stop(below).mix(stop(below + 1), scaled - below as f32)
        }
    }
}

fn sampled(angle: f32, colors: [Color; SAMPLES]) -> Ink {
    if colors.iter().all(|color| *color == colors[0]) {
        return Ink::Solid(colors[0]);
    }
    let mut gradient = Gradient::linear(angle, colors[0], colors[SAMPLES - 1]);
    for (index, color) in colors.iter().enumerate().take(SAMPLES - 1).skip(1) {
        gradient = gradient
            .with_stop(index as f32 / (SAMPLES - 1) as f32, *color)
            .expect("the sampled stops fit in a gradient");
    }
    Ink::Gradient(gradient)
}
