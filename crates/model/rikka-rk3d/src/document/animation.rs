use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::{ElementRef, PartRef};

/// A short motion that belongs to the model, such as a lid that opens.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Animation {
    pub name: String,
    pub looping: bool,
    pub channels: Vec<AnimationChannel>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationChannel {
    pub target: AnimationTarget,
    pub interpolation: KeyInterpolation,
    /// Seconds, rising.
    pub times: Vec<f32>,
    /// The values of every key in turn; cubic keys hold the incoming tangent, the value and
    /// the outgoing tangent.
    pub values: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeyInterpolation {
    Step,
    #[default]
    Linear,
    Cubic,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum AnimationTarget {
    Translation { bone: ElementRef },
    Rotation { bone: ElementRef },
    Scale { bone: ElementRef },
    Morph { morph: ElementRef },
    Expression { expression: Key },
    Visibility { part: PartRef },
    Number { name: String },
}

impl AnimationTarget {
    /// How many numbers one value has.
    #[must_use]
    pub fn width(&self) -> usize {
        match self {
            Self::Translation { .. } | Self::Scale { .. } => 3,
            Self::Rotation { .. } => 4,
            Self::Morph { .. }
            | Self::Expression { .. }
            | Self::Visibility { .. }
            | Self::Number { .. } => 1,
        }
    }
}

impl AnimationChannel {
    #[must_use]
    pub fn expected_values(&self) -> usize {
        let blocks = match self.interpolation {
            KeyInterpolation::Cubic => 3,
            KeyInterpolation::Step | KeyInterpolation::Linear => 1,
        };
        self.times.len() * blocks * self.target.width()
    }
}
