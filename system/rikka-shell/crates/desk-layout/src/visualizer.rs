use std::ops::RangeInclusive;

use rikka_types::Color;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::area::tidy;

pub const BARS: RangeInclusive<u16> = 8..=160;
pub const LOWEST: RangeInclusive<u16> = 20..=1_000;
pub const HIGHEST: RangeInclusive<u16> = 1_000..=20_000;
pub const LEAST_SPAN: u16 = 4;
pub const GAIN: RangeInclusive<f32> = -24.0..=24.0;
pub const RANGE: RangeInclusive<f32> = 24.0..=96.0;
pub const THICKNESS: RangeInclusive<f32> = 0.1..=1.0;
pub const OPACITY: RangeInclusive<f32> = 0.1..=1.0;
pub const COLORS: RangeInclusive<usize> = 2..=4;

const UNIT: RangeInclusive<f32> = 0.0..=1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Style {
    #[default]
    Bars,
    Mirrored,
    Blocks,
    Curve,
    Radial,
    Scope,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Channels {
    #[default]
    Mono,
    Stereo,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    #[default]
    Bottom,
    Top,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Paint {
    #[default]
    Theme,
    Solid,
    Gradient,
    Rainbow,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    #[default]
    Height,
    Frequency,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Backing {
    Card,
    #[default]
    Bare,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swatch(Color);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "kebab-case")]
pub struct Visualizer {
    pub style: Style,
    pub bars: u16,
    pub lowest: u16,
    pub highest: u16,
    pub channels: Channels,
    pub auto_gain: bool,
    #[serde(serialize_with = "tidy")]
    pub gain: f32,
    #[serde(serialize_with = "tidy")]
    pub range: f32,
    #[serde(serialize_with = "tidy")]
    pub smoothing: f32,
    #[serde(serialize_with = "tidy")]
    pub fall: f32,
    #[serde(serialize_with = "tidy")]
    pub spread: f32,
    pub peaks: bool,
    #[serde(serialize_with = "tidy")]
    pub thickness: f32,
    #[serde(serialize_with = "tidy")]
    pub roundness: f32,
    pub origin: Origin,
    pub fill: bool,
    pub paint: Paint,
    #[serde(deserialize_with = "readable_swatches")]
    pub colors: Vec<Swatch>,
    pub direction: Direction,
    #[serde(serialize_with = "tidy")]
    pub opacity: f32,
    #[serde(serialize_with = "tidy")]
    pub glow: f32,
    pub backing: Backing,
    pub art: bool,
}

impl Style {
    #[must_use]
    pub fn is_spectrum(self) -> bool {
        self != Style::Scope
    }

    #[must_use]
    pub fn has_origin(self) -> bool {
        matches!(self, Style::Bars | Style::Blocks | Style::Curve)
    }

    #[must_use]
    pub fn fills(self) -> bool {
        matches!(self, Style::Curve | Style::Scope)
    }
}

impl Swatch {
    #[must_use]
    pub fn new(color: Color) -> Swatch {
        Swatch(color)
    }

    #[must_use]
    pub fn color(self) -> Color {
        self.0
    }

    #[must_use]
    pub fn parse(hex: &str) -> Option<Swatch> {
        Color::parse_hex(hex.trim()).map(Swatch)
    }
}

impl Serialize for Swatch {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0.to_hex())
    }
}

fn readable_swatches<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Swatch>, D::Error> {
    let written = Vec::<String>::deserialize(deserializer)?;
    Ok(written
        .iter()
        .filter_map(|hex| Swatch::parse(hex))
        .collect())
}

impl Default for Visualizer {
    fn default() -> Visualizer {
        Visualizer {
            style: Style::Bars,
            bars: 64,
            lowest: 40,
            highest: 16_000,
            channels: Channels::Mono,
            auto_gain: true,
            gain: 0.0,
            range: 60.0,
            smoothing: 0.4,
            fall: 0.5,
            spread: 0.0,
            peaks: false,
            thickness: 0.6,
            roundness: 1.0,
            origin: Origin::Bottom,
            fill: true,
            paint: Paint::Theme,
            colors: default_colors(),
            direction: Direction::Height,
            opacity: 1.0,
            glow: 0.0,
            backing: Backing::Bare,
            art: true,
        }
    }
}

fn default_colors() -> Vec<Swatch> {
    [0x89b4fa, 0xcba6f7, 0xf5c2e7]
        .map(|rgb| Swatch(Color::hex(rgb)))
        .to_vec()
}

impl Visualizer {
    pub(crate) fn sanitized(self) -> Visualizer {
        let lowest = self.lowest.clamp(*LOWEST.start(), *LOWEST.end());
        let highest = self
            .highest
            .clamp(*HIGHEST.start(), *HIGHEST.end())
            .max(lowest * LEAST_SPAN);
        let defaults = Visualizer::default();
        let mut colors = self.colors;
        colors.truncate(*COLORS.end());
        while colors.len() < *COLORS.start() {
            colors.push(defaults.colors[colors.len()]);
        }
        Visualizer {
            bars: self.bars.clamp(*BARS.start(), *BARS.end()),
            lowest,
            highest,
            gain: within(self.gain, &GAIN, defaults.gain),
            range: within(self.range, &RANGE, defaults.range),
            smoothing: within(self.smoothing, &UNIT, defaults.smoothing),
            fall: within(self.fall, &UNIT, defaults.fall),
            spread: within(self.spread, &UNIT, defaults.spread),
            thickness: within(self.thickness, &THICKNESS, defaults.thickness),
            roundness: within(self.roundness, &UNIT, defaults.roundness),
            colors,
            opacity: within(self.opacity, &OPACITY, defaults.opacity),
            glow: within(self.glow, &UNIT, defaults.glow),
            ..self
        }
    }
}

fn within(value: f32, range: &RangeInclusive<f32>, fallback: f32) -> f32 {
    match value.is_finite() {
        true => value.clamp(*range.start(), *range.end()),
        false => fallback,
    }
}
