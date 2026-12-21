use std::ops::RangeInclusive;
use std::rc::Rc;

use desk_layout::visualizer::{self, Backing, Channels, Direction, Origin, Paint, Style, Swatch};
use desk_layout::{Content, Visualizer};
use rikka_format::percent;
use rikka_types::Color;
use rikka_ui::{
    Align, Element, Label, Length, MaterialSymbol, Space, Styled, TextStyled, View, motion, text,
    tr,
};
use rikka_widgets::{
    ButtonVariant, ControlSize, button, collapsible, color_well, column, field, icon, row, row_of,
    segmented, slider,
};

use crate::widgets::kit::{dial, section};
use crate::widgets::options::{Change, Restyle, edited, toggle};

const STYLES: [(Style, MaterialSymbol); 6] = [
    (Style::Bars, MaterialSymbol::EQUALIZER),
    (Style::Mirrored, MaterialSymbol::GRAPHIC_EQ),
    (Style::Blocks, MaterialSymbol::GRID_VIEW),
    (Style::Curve, MaterialSymbol::SHOW_CHART),
    (Style::Radial, MaterialSymbol::BLUR_CIRCULAR),
    (Style::Scope, MaterialSymbol::WAVES),
];
const BACKINGS: [Backing; 2] = [Backing::Card, Backing::Bare];
const ORIGINS: [Origin; 2] = [Origin::Bottom, Origin::Top];
const PAINTS: [Paint; 4] = [Paint::Theme, Paint::Solid, Paint::Gradient, Paint::Rainbow];
const DIRECTIONS: [Direction; 2] = [Direction::Height, Direction::Frequency];
const CHANNELS: [Channels; 2] = [Channels::Mono, Channels::Stereo];
const UNIT: RangeInclusive<f32> = 0.0..=1.0;
const SWATCH_GLYPH: f32 = 16.0;
const KILO: f32 = 1_000.0;
const HERTZ_STEPS: [(f32, f32); 3] = [(100.0, 1.0), (1_000.0, 5.0), (10_000.0, 50.0)];
const LARGEST_HERTZ_STEP: f32 = 100.0;
const NEW_SWATCH: u32 = 0xf38ba8;

struct Editor<'a> {
    current: &'a Visualizer,
    restyle: &'a Restyle,
}

#[must_use]
pub(crate) fn options(current: &Visualizer, restyle: &Restyle) -> Element {
    let editor = Editor { current, restyle };
    let style = current.style;
    column! {
        section(tr!("shell.desk.widget.visualizer.look"));
        editor.styles();
        editor.choice(
            tr!("shell.desk.widget.visualizer.backing"),
            &BACKINGS,
            current.backing,
            |backing| match backing {
                Backing::Card => tr!("shell.desk.widget.visualizer.card"),
                Backing::Bare => tr!("shell.desk.widget.visualizer.bare"),
            },
            |visualizer, backing| visualizer.backing = backing,
        );
        collapsible(style.has_origin().then(|| editor.choice(
            tr!("shell.desk.widget.visualizer.origin"),
            &ORIGINS,
            current.origin,
            |origin| match origin {
                Origin::Bottom => tr!("shell.desk.widget.visualizer.bottom"),
                Origin::Top => tr!("shell.desk.widget.visualizer.top"),
            },
            |visualizer, origin| visualizer.origin = origin,
        )));
        collapsible(style.fills().then(|| editor.switch(
            tr!("shell.desk.widget.visualizer.fill"),
            current.fill,
            |visualizer, fill| visualizer.fill = fill,
        )));
        collapsible((style == Style::Radial).then(|| editor.switch(
            tr!("shell.desk.widget.visualizer.art"),
            current.art,
            |visualizer, art| visualizer.art = art,
        )));
        editor.dial(
            tr!("shell.desk.widget.visualizer.thickness"),
            current.thickness,
            visualizer::THICKNESS,
            percent(current.thickness),
            |visualizer, thickness| visualizer.thickness = thickness,
        );
        collapsible(matches!(style, Style::Bars | Style::Mirrored | Style::Blocks).then(|| {
            editor.dial(
                tr!("shell.desk.widget.visualizer.roundness"),
                current.roundness,
                UNIT,
                percent(current.roundness),
                |visualizer, roundness| visualizer.roundness = roundness,
            )
        }));
        editor.dial(
            tr!("shell.desk.widget.visualizer.glow"),
            current.glow,
            UNIT,
            percent(current.glow),
            |visualizer, glow| visualizer.glow = glow,
        );
        editor.dial(
            tr!("shell.desk.widget.visualizer.opacity"),
            current.opacity,
            visualizer::OPACITY,
            percent(current.opacity),
            |visualizer, opacity| visualizer.opacity = opacity,
        );

        section(tr!("shell.desk.widget.visualizer.color"));
        editor.choice(
            tr!("shell.desk.widget.visualizer.paint"),
            &PAINTS,
            current.paint,
            |paint| match paint {
                Paint::Theme => tr!("shell.desk.widget.visualizer.theme"),
                Paint::Solid => tr!("shell.desk.widget.visualizer.solid"),
                Paint::Gradient => tr!("shell.desk.widget.visualizer.gradient"),
                Paint::Rainbow => tr!("shell.desk.widget.visualizer.rainbow"),
            },
            |visualizer, paint| visualizer.paint = paint,
        );
        collapsible(matches!(current.paint, Paint::Solid | Paint::Gradient).then(|| editor.swatches()));
        collapsible((current.paint != Paint::Solid).then(|| editor.choice(
            tr!("shell.desk.widget.visualizer.direction"),
            &DIRECTIONS,
            current.direction,
            |direction| match direction {
                Direction::Height => tr!("shell.desk.widget.visualizer.by-height"),
                Direction::Frequency => tr!("shell.desk.widget.visualizer.by-frequency"),
            },
            |visualizer, direction| visualizer.direction = direction,
        )));

        section(tr!("shell.desk.widget.visualizer.sound"));
        editor.choice(
            tr!("shell.desk.widget.visualizer.channels"),
            &CHANNELS,
            current.channels,
            |channels| match channels {
                Channels::Mono => tr!("shell.desk.widget.visualizer.mono"),
                Channels::Stereo => tr!("shell.desk.widget.visualizer.stereo"),
            },
            |visualizer, channels| visualizer.channels = channels,
        );
        collapsible(style.is_spectrum().then(|| editor.spectrum()));
        editor.switch(
            tr!("shell.desk.widget.visualizer.auto-gain"),
            current.auto_gain,
            |visualizer, auto_gain| visualizer.auto_gain = auto_gain,
        );
        collapsible((!current.auto_gain).then(|| editor.dial(
            tr!("shell.desk.widget.visualizer.gain"),
            current.gain,
            visualizer::GAIN,
            decibels(&format!("{:+.0}", current.gain)),
            |visualizer, gain| visualizer.gain = gain.round(),
        )));

        collapsible(style.is_spectrum().then(|| editor.motion()));
    }
    .gap(Space::NORMAL)
    .fill_width()
    .build()
}

impl Editor<'_> {
    fn send<V: 'static>(
        &self,
        through: &Change,
        apply: impl Fn(&mut Visualizer, V) + 'static,
    ) -> impl Fn(V) + 'static {
        edited(through, self.current, Content::Visualizer, apply)
    }

    fn styles(&self) -> Element {
        let at = STYLES
            .iter()
            .position(|(style, _)| *style == self.current.style)
            .unwrap_or_default();
        let choose = self.send(&self.restyle.change, |visualizer, at: usize| {
            if let Some((style, _)) = STYLES.get(at) {
                visualizer.style = *style;
            }
        });
        column! {
            field(
                tr!("shell.desk.widget.visualizer.style"),
                motion::swap(self.current.style, text(style_name(self.current.style)).no_wrap()),
            );
            segmented(at)
                .glyphs(STYLES.map(|(_, glyph)| glyph))
                .control_size(ControlSize::Small)
                .on_select(move |at: usize| choose(at))
                .fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width()
        .build()
    }

    fn choice<T: Copy + PartialEq + 'static>(
        &self,
        label: Label,
        choices: &'static [T],
        current: T,
        named: impl Fn(T) -> Label,
        apply: impl Fn(&mut Visualizer, T) + 'static,
    ) -> Element {
        let at = choices
            .iter()
            .position(|choice| *choice == current)
            .unwrap_or_default();
        let choose = self.send(&self.restyle.change, move |visualizer, at: usize| {
            if let Some(choice) = choices.get(at) {
                apply(visualizer, *choice);
            }
        });
        column! {
            text(label).muted();
            segmented(at)
                .segments(choices.iter().map(|choice| named(*choice)))
                .control_size(ControlSize::Small)
                .on_select(move |at: usize| choose(at))
                .fill_width();
        }
        .gap(Space::TIGHT)
        .fill_width()
        .build()
    }

    fn switch(
        &self,
        label: Label,
        on: bool,
        apply: impl Fn(&mut Visualizer, bool) + 'static,
    ) -> Element {
        toggle(label, on, self.send(&self.restyle.change, apply))
    }

    fn dial(
        &self,
        label: Label,
        value: f32,
        range: RangeInclusive<f32>,
        reading: impl Into<Label>,
        apply: impl Fn(&mut Visualizer, f32) + 'static,
    ) -> Element {
        let tune = self.send(&self.restyle.tune, apply);
        let settle = Rc::clone(&self.restyle.settle);
        dial(
            label,
            reading,
            value,
            slider(value)
                .range(range)
                .on_change(move |value: f32| tune(value))
                .on_commit(move |_: f32| settle()),
        )
    }

    fn swatches(&self) -> Element {
        let shown = match self.current.paint {
            Paint::Solid => 1,
            _ => self.current.colors.len(),
        };
        let wells = self
            .current
            .colors
            .iter()
            .take(shown)
            .enumerate()
            .map(|(at, swatch)| {
                let tune = self.send(&self.restyle.tune, move |visualizer, color: Color| {
                    if let Some(slot) = visualizer.colors.get_mut(at) {
                        *slot = Swatch::new(color);
                    }
                });
                let settle = Rc::clone(&self.restyle.settle);
                motion::mark(
                    at,
                    color_well(swatch.color())
                        .alpha(false)
                        .control_size(ControlSize::Small)
                        .on_change(move |color: Color| tune(color))
                        .on_commit(move |_: Color| settle()),
                )
            });
        let gradient = self.current.paint == Paint::Gradient;
        let count = self.current.colors.len();
        let add = self.send(&self.restyle.change, |visualizer, (): ()| {
            visualizer.colors.push(Swatch::new(Color::hex(NEW_SWATCH)));
        });
        let remove = self.send(&self.restyle.change, |visualizer, (): ()| {
            visualizer.colors.pop();
        });
        field(
            tr!("shell.desk.widget.visualizer.colors"),
            row! {
                row_of(wells).gap(Space::TIGHT);
                if gradient {
                    glyph_button(MaterialSymbol::REMOVE, count > *visualizer::COLORS.start(), move || remove(()));
                    glyph_button(MaterialSymbol::ADD, count < *visualizer::COLORS.end(), move || add(()));
                }
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .build()
    }

    fn spectrum(&self) -> Element {
        let current = self.current;
        column! {
            self.dial(
                tr!("shell.desk.widget.visualizer.bars"),
                f32::from(current.bars),
                f32::from(*visualizer::BARS.start())..=f32::from(*visualizer::BARS.end()),
                current.bars.to_string(),
                |visualizer, bars| visualizer.bars = bars.round() as u16,
            );
            self.dial(
                tr!("shell.desk.widget.visualizer.lowest"),
                along(current.lowest, &visualizer::LOWEST),
                UNIT,
                hertz(current.lowest),
                |visualizer, along| {
                    let lowest = hertz_at(along, &visualizer::LOWEST);
                    visualizer.lowest = lowest;
                    visualizer.highest = visualizer.highest.max(lowest * visualizer::LEAST_SPAN);
                },
            );
            self.dial(
                tr!("shell.desk.widget.visualizer.highest"),
                along(current.highest, &visualizer::HIGHEST),
                UNIT,
                hertz(current.highest),
                |visualizer, along| {
                    let highest = hertz_at(along, &visualizer::HIGHEST);
                    visualizer.highest = highest.max(visualizer.lowest * visualizer::LEAST_SPAN);
                },
            );
            self.dial(
                tr!("shell.desk.widget.visualizer.range"),
                current.range,
                visualizer::RANGE,
                decibels(&format!("{:.0}", current.range)),
                |visualizer, range| visualizer.range = range.round(),
            );
        }
        .gap(Space::NORMAL)
        .fill_width()
        .build()
    }

    fn motion(&self) -> Element {
        let current = self.current;
        column! {
            section(tr!("shell.desk.widget.visualizer.motion"));
            self.dial(
                tr!("shell.desk.widget.visualizer.smoothing"),
                current.smoothing,
                UNIT,
                percent(current.smoothing),
                |visualizer, smoothing| visualizer.smoothing = smoothing,
            );
            self.dial(
                tr!("shell.desk.widget.visualizer.fall"),
                current.fall,
                UNIT,
                percent(current.fall),
                |visualizer, fall| visualizer.fall = fall,
            );
            self.dial(
                tr!("shell.desk.widget.visualizer.spread"),
                current.spread,
                UNIT,
                percent(current.spread),
                |visualizer, spread| visualizer.spread = spread,
            );
            self.switch(
                tr!("shell.desk.widget.visualizer.peaks"),
                current.peaks,
                |visualizer, peaks| visualizer.peaks = peaks,
            );
        }
        .gap(Space::NORMAL)
        .fill_width()
        .build()
    }
}

fn glyph_button(symbol: MaterialSymbol, enabled: bool, press: impl Fn() + 'static) -> Element {
    button(icon(symbol).extent(Length::px(SWATCH_GLYPH)))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .icon_only()
        .enabled(enabled)
        .on_press(press)
        .build()
}

fn style_name(style: Style) -> Label {
    match style {
        Style::Bars => tr!("shell.desk.widget.visualizer.bars-style"),
        Style::Mirrored => tr!("shell.desk.widget.visualizer.mirrored"),
        Style::Blocks => tr!("shell.desk.widget.visualizer.blocks"),
        Style::Curve => tr!("shell.desk.widget.visualizer.curve"),
        Style::Radial => tr!("shell.desk.widget.visualizer.radial"),
        Style::Scope => tr!("shell.desk.widget.visualizer.scope"),
    }
}

fn along(hertz: u16, range: &RangeInclusive<u16>) -> f32 {
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    ((f32::from(hertz) / low).ln() / (high / low).ln()).clamp(0.0, 1.0)
}

fn hertz_at(along: f32, range: &RangeInclusive<u16>) -> u16 {
    let (low, high) = (f32::from(*range.start()), f32::from(*range.end()));
    let hertz = low * (high / low).powf(along.clamp(0.0, 1.0));
    let step = HERTZ_STEPS
        .iter()
        .find(|(below, _)| hertz < *below)
        .map_or(LARGEST_HERTZ_STEP, |(_, step)| *step);
    ((hertz / step).round() * step).clamp(low, high) as u16
}

fn hertz(hertz: u16) -> Label {
    match f32::from(hertz) >= KILO {
        true => {
            let kilo = format!("{:.1}", f32::from(hertz) / KILO);
            let kilo = kilo.trim_end_matches(".0");
            tr!("shell.desk.widget.visualizer.kilohertz", value = kilo)
        }
        false => tr!("shell.desk.widget.visualizer.hertz", value = hertz),
    }
}

fn decibels(shown: &str) -> Label {
    tr!("shell.desk.widget.visualizer.decibels", value = shown)
}
