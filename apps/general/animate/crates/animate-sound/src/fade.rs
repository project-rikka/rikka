use std::f64::consts::FRAC_PI_2;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeShape {
    #[default]
    Linear,
    EqualPower,
    Logarithmic,
    Exponential,
    SCurve,
}

impl FadeShape {
    pub const ALL: [FadeShape; 5] = [
        Self::Linear,
        Self::EqualPower,
        Self::Logarithmic,
        Self::Exponential,
        Self::SCurve,
    ];

    #[must_use]
    pub fn rise(self, progress: f64) -> f64 {
        let x = progress.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EqualPower => (x * FRAC_PI_2).sin(),
            Self::Logarithmic => 1.0 - (1.0 - x) * (1.0 - x),
            Self::Exponential => x * x,
            Self::SCurve => (1.0 - (x * std::f64::consts::PI).cos()) * 0.5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fade {
    pub length: f64,
    pub shape: FadeShape,
}

impl Fade {
    pub const NONE: Fade = Fade {
        length: 0.0,
        shape: FadeShape::Linear,
    };

    #[must_use]
    pub fn new(length: f64, shape: FadeShape) -> Self {
        Self { length, shape }
    }

    #[must_use]
    pub fn is_none(&self) -> bool {
        self.length <= 0.0
    }

    pub(crate) fn gain(&self, into: f64) -> f64 {
        match self.length > 0.0 && into < self.length {
            true => self.shape.rise(into / self.length),
            false => 1.0,
        }
    }

    pub(crate) fn limited(self, longest: f64) -> Self {
        Self {
            length: self.length.clamp(0.0, longest.max(0.0)),
            ..self
        }
    }
}
