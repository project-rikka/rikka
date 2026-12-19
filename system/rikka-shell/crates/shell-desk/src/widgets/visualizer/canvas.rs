use std::f32::consts::TAU;
use std::time::Duration;

use desk_layout::Visualizer;
use desk_layout::visualizer::{Channels, Style};
use rikka_audio_spectrum::{
    Analyzer, Bands, Channels as Layout, Dynamics, Scope, Sensitivity, Signal, Tuning,
};
use rikka_sound::Tap;
use rikka_ui::{ImageSource, Layout as Arrangement, PaintCtx, Style as Styling, Widget, motion};
use shell_feeds::{Heard, Listener, fitted, same_tap};

use crate::widgets::visualizer::inks::Inks;
use crate::widgets::visualizer::lines::{self, Trace};
use crate::widgets::visualizer::radial::{self, Center};
use crate::widgets::visualizer::{Look, Plot, columns, demo};

const SCOPE_SPAN: Duration = Duration::from_millis(24);
const SCOPE_PITCH: f32 = 3.0;
const LEAST_POINTS: usize = 32;
const MOST_POINTS: usize = 512;
const RAINBOW_DRIFT: f32 = 0.03;
const SPIN: f32 = 0.6;
const BASS_SHARE: usize = 6;
const DEMO_RIGHT: f32 = 0.18;

#[derive(PartialEq)]
pub(super) struct Cover {
    pub(super) source: ImageSource,
    pub(super) spinning: bool,
}

#[derive(Widget)]
pub(super) struct Canvas {
    #[debug]
    visualizer: Visualizer,
    tap: Option<Tap>,
    cover: Option<Cover>,
    #[debug]
    demo: bool,
    #[style]
    style: Styling,
}

#[derive(Debug, Default)]
pub(super) struct Hearing {
    listener: Listener,
    analyzer: Option<Analyzer>,
    dynamics: Dynamics,
    scope: Option<(u32, Scope)>,
    resting: Vec<f32>,
    left: Vec<f32>,
    right: Vec<f32>,
    turn: f32,
    drift: f32,
}

#[must_use]
pub(super) fn canvas(
    visualizer: Visualizer,
    tap: Option<Tap>,
    cover: Option<Cover>,
    demo: bool,
) -> Canvas {
    Canvas {
        visualizer,
        tap,
        cover,
        demo,
        style: Styling::default(),
    }
}

impl Canvas {
    fn layout(&self) -> Layout {
        match self.visualizer.channels {
            Channels::Mono => Layout::Mono,
            Channels::Stereo => Layout::Stereo,
        }
    }

    fn sensitivity(&self) -> Sensitivity {
        match self.visualizer.auto_gain {
            true => Sensitivity::Auto,
            false => Sensitivity::Fixed(self.visualizer.gain),
        }
    }

    fn tuning(&self) -> Tuning {
        let visualizer = &self.visualizer;
        Tuning {
            sensitivity: self.sensitivity(),
            range: visualizer.range,
            smoothing: visualizer.smoothing,
            fall: visualizer.fall,
            spread: visualizer.spread,
        }
    }

    fn bands(&self) -> Bands {
        Bands {
            count: usize::from(self.visualizer.bars),
            lowest: f32::from(self.visualizer.lowest),
            highest: f32::from(self.visualizer.highest),
        }
    }

    fn spectrum(
        &self,
        hearing: &mut Hearing,
        heard: &Heard<'_>,
        ctx: &mut PaintCtx<'_>,
        plotting: (Look, &Inks),
        draw: fn(&mut PaintCtx<'_>, &Plot<'_>),
    ) -> bool {
        let Hearing {
            analyzer,
            dynamics,
            resting,
            turn,
            ..
        } = hearing;
        if let Some(tap) = &self.tap {
            fitted(analyzer, self.bands(), self.layout(), tap.sample_rate()).hear(heard.frames);
        }
        dynamics.retune(self.tuning());
        match analyzer.as_mut().filter(|_| heard.fresh) {
            Some(analyzer) => {
                dynamics.advance(analyzer.analyse(), heard.elapsed);
            }
            None => {
                let bars = self.layout().bars(usize::from(self.visualizer.bars));
                match self.demo {
                    true => demo::spectrum(bars, self.layout() == Layout::Stereo, resting),
                    false => {
                        resting.clear();
                        resting.resize(bars, 0.0);
                    }
                }
                dynamics.settle(resting, heard.elapsed);
            }
        }
        let spinning = self.cover.as_ref().is_some_and(|cover| cover.spinning);
        if spinning && heard.fresh {
            *turn = (*turn + SPIN * heard.elapsed.as_secs_f32()) % TAU;
        }
        let values = dynamics.values();
        let (look, inks) = plotting;
        let plot = Plot {
            rect: ctx.bounds(),
            values,
            peaks: (look.peaks > 0.0).then(|| dynamics.peaks()),
            inks,
            look,
            center: (look.hub > 0.0).then(|| Center {
                cover: self.cover.as_ref().map(|cover| &cover.source),
                turn: *turn,
                pulse: bass(values, self.layout()),
            }),
        };
        draw(ctx, &plot);
        !dynamics.is_still()
    }

    fn scope(
        &self,
        hearing: &mut Hearing,
        heard: &Heard<'_>,
        ctx: &mut PaintCtx<'_>,
        plotting: (Look, &Inks),
    ) -> bool {
        let Hearing {
            scope, left, right, ..
        } = hearing;
        if let Some(tap) = &self.tap {
            let rate = tap.sample_rate();
            if scope.as_ref().is_none_or(|(heard, _)| *heard != rate) {
                *scope = Some((rate, Scope::new(rate, SCOPE_SPAN)));
            }
            if let Some((_, scope)) = scope {
                scope.hear(heard.frames);
            }
        }
        let bounds = ctx.bounds();
        let points =
            ((bounds.width() / SCOPE_PITCH).round() as usize).clamp(LEAST_POINTS, MOST_POINTS);
        left.resize(points, 0.0);
        right.resize(points, 0.0);
        let stereo = self.layout() == Layout::Stereo;
        let live = match scope.as_mut().filter(|_| heard.fresh) {
            Some((_, scope)) => {
                let sweep = scope.sweep(self.sensitivity(), heard.elapsed);
                match stereo {
                    true => {
                        sweep.trace(Signal::Left, left);
                        sweep.trace(Signal::Right, right);
                    }
                    false => sweep.trace(Signal::Mix, left),
                }
                !sweep.is_silent()
            }
            None => false,
        };
        if !live {
            match self.demo {
                true => {
                    demo::trace(0.0, left);
                    demo::trace(DEMO_RIGHT, right);
                }
                false => {
                    left.fill(0.0);
                    right.fill(0.0);
                }
            }
        }
        let (look, inks) = plotting;
        lines::scope(
            ctx,
            &Trace {
                rect: bounds,
                left,
                right: stereo.then_some(right.as_slice()),
                inks,
                look,
            },
        );
        live
    }
}

fn bass(values: &[f32], layout: Layout) -> f32 {
    let share = (values.len() / BASS_SHARE).max(1);
    let lows = match layout {
        Layout::Mono => &values[..share.min(values.len())],
        Layout::Stereo => {
            let (middle, half) = (values.len() / 2, share.div_ceil(2));
            &values[middle.saturating_sub(half)..(middle + half).min(values.len())]
        }
    };
    match lows.is_empty() {
        true => 0.0,
        false => lows.iter().sum::<f32>() / lows.len() as f32,
    }
}

fn shown(on: bool) -> f32 {
    f32::from(u8::from(on))
}

impl Widget for Canvas {
    type State = Hearing;

    fn layout(&self) -> Arrangement {
        Arrangement::DEFAULT.with(&self.style)
    }

    fn paint(&self, hearing: &mut Hearing, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        if bounds.width() <= 1.0 || bounds.height() <= 1.0 {
            return;
        }
        let mut listener = std::mem::take(&mut hearing.listener);
        let heard = listener.hear(self.tap.as_ref(), ctx.now());
        if heard.fresh {
            hearing.drift += heard.elapsed.as_secs_f32() * RAINBOW_DRIFT;
        }
        let visualizer = &self.visualizer;
        let look = Look {
            thickness: ctx.animate_curve("thickness", visualizer.thickness, motion::MORPH),
            roundness: ctx.animate_curve("roundness", visualizer.roundness, motion::MORPH),
            glow: ctx.animate_curve("glow", visualizer.glow, motion::COLOR),
            fill: ctx.animate_curve("fill", shown(visualizer.fill), motion::COLOR),
            peaks: ctx.animate_curve("peaks", shown(visualizer.peaks), motion::COLOR),
            hub: ctx.animate_curve("hub", shown(visualizer.art), motion::COLOR),
            origin: visualizer.origin,
        };
        let inks = Inks::resolve(
            visualizer.paint,
            &visualizer.colors,
            visualizer.direction,
            hearing.drift,
            ctx,
        );
        let opacity = ctx.animate_curve("opacity", visualizer.opacity, motion::COLOR);
        let mut moving = false;
        ctx.with_opacity(opacity, |ctx| {
            let plotting = (look, &inks);
            let mut spectrum = |draw: fn(&mut PaintCtx<'_>, &Plot<'_>)| {
                self.spectrum(hearing, &heard, ctx, plotting, draw)
            };
            moving = match visualizer.style {
                Style::Bars => spectrum(columns::bars),
                Style::Mirrored => spectrum(columns::mirrored),
                Style::Blocks => spectrum(columns::blocks),
                Style::Curve => spectrum(lines::curve),
                Style::Radial => spectrum(radial::radial),
                Style::Scope => self.scope(hearing, &heard, ctx, plotting),
            };
        });
        let fresh = heard.fresh;
        hearing.listener = listener;
        Listener::pace(ctx, self.tap.as_ref(), moving || fresh);
    }

    fn same(&self, other: &Self) -> bool {
        self.visualizer == other.visualizer
            && same_tap(self.tap.as_ref(), other.tap.as_ref())
            && self.cover == other.cover
            && self.demo == other.demo
            && self.style == other.style
    }
}
