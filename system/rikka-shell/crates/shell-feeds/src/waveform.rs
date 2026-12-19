use rikka_audio_spectrum::{Analyzer, Bands, Channels, Dynamics, Sensitivity, Tuning};
use rikka_sound::Tap;
use rikka_types::{Color, Rect};
use rikka_ui::{Element, Layout, Length, PaintCtx, Quad, View, Widget};

use crate::listener::{Listener, fitted, same_tap};

const BAR_SHARE: f32 = 0.6;
const LOWEST: f32 = 50.0;
const HIGHEST: f32 = 16_000.0;
const HOUSE: Tuning = Tuning {
    sensitivity: Sensitivity::Fixed(12.0),
    range: 54.0,
    smoothing: 0.2,
    fall: 0.6,
    spread: 0.0,
};

#[derive(Debug)]
pub struct Waveform {
    tap: Option<Tap>,
    bars: usize,
    height: f32,
    bar: f32,
    color: Color,
}

#[derive(Debug)]
pub struct Levels {
    listener: Listener,
    analyzer: Option<Analyzer>,
    dynamics: Dynamics,
    quiet: Vec<f32>,
}

pub fn waveform(tap: Option<Tap>, bars: usize, height: f32) -> Waveform {
    Waveform {
        tap,
        bars: bars.max(1),
        height,
        bar: (height / 5.0).max(2.0),
        color: Color::TRANSPARENT,
    }
}

impl Waveform {
    #[must_use]
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    fn width(&self) -> f32 {
        let pitch = self.bar / BAR_SHARE;
        pitch * (self.bars - 1) as f32 + self.bar
    }
}

impl Default for Levels {
    fn default() -> Levels {
        Levels {
            listener: Listener::default(),
            analyzer: None,
            dynamics: Dynamics::new(HOUSE),
            quiet: Vec::new(),
        }
    }
}

impl Levels {
    pub fn listen(&mut self, tap: Option<&Tap>, bars: usize, ctx: &mut PaintCtx<'_>) -> &[f32] {
        let heard = self.listener.hear(tap, ctx.now());
        let (elapsed, fresh) = (heard.elapsed, heard.fresh);
        if let Some(tap) = tap {
            let bands = Bands {
                count: bars,
                lowest: LOWEST,
                highest: HIGHEST,
            };
            fitted(&mut self.analyzer, bands, Channels::Mono, tap.sample_rate()).hear(heard.frames);
        }
        match self.analyzer.as_mut().filter(|_| fresh) {
            Some(analyzer) => self.dynamics.advance(analyzer.analyse(), elapsed),
            None => {
                self.quiet.resize(bars, 0.0);
                self.dynamics.settle(&self.quiet, elapsed)
            }
        };
        Listener::pace(ctx, tap, fresh || !self.dynamics.is_still());
        self.dynamics.values()
    }
}

impl Widget for Waveform {
    type State = Levels;

    fn layout(&self) -> Layout {
        Layout::row()
            .size(Length::px(self.width()), Length::px(self.height))
            .fixed()
    }

    fn paint(&self, levels: &mut Levels, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        let pitch = self.bar / BAR_SHARE;
        let room = bounds.height() - self.bar;
        let shown = levels.listen(self.tap.as_ref(), self.bars, ctx);
        for (index, shown) in shown.iter().enumerate() {
            let tall = self.bar + room * shown;
            ctx.draw_quad(
                Quad::new(Rect::new(
                    bounds.x() + pitch * index as f32,
                    bounds.y() + (bounds.height() - tall) / 2.0,
                    self.bar,
                    tall,
                ))
                .fill(self.color)
                .radius(self.bar / 2.0),
            );
        }
    }

    fn same(&self, other: &Self) -> bool {
        same_tap(self.tap.as_ref(), other.tap.as_ref())
            && self.bars == other.bars
            && self.height == other.height
            && self.color == other.color
    }

    fn debug_name(&self) -> &'static str {
        "Waveform"
    }
}

impl View for Waveform {
    fn build(self) -> Element {
        Element::new(self)
    }
}
