use glam::{Vec3, Vec4};
use rikka_types::{Color, srgb};
use serde::{Deserialize, Deserializer};

/// A color written as `#rrggbb` or `#rrggbbaa`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hue(Color);

impl Hue {
    /// The values pixels hold.
    #[must_use]
    pub fn encoded(self) -> Vec4 {
        Vec4::new(self.0.r, self.0.g, self.0.b, self.0.a)
    }

    /// The amounts of light.
    #[must_use]
    pub fn light(self) -> Vec4 {
        let [r, g, b] = [self.0.r, self.0.g, self.0.b].map(srgb::to_linear);
        Vec4::new(r, g, b, self.0.a)
    }
}

impl<'de> Deserialize<'de> for Hue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Hue, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.starts_with('#')
            .then(|| Color::parse_hex(&text))
            .flatten()
            .map(Hue)
            .ok_or_else(|| {
                serde::de::Error::custom(format!(
                    "\"{text}\" is no color; write \"#rrggbb\" or \"#rrggbbaa\""
                ))
            })
    }
}

/// One number for all three axes, or one for each.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Scale {
    Even(f32),
    Each(Vec3),
}

impl Scale {
    pub(crate) fn factors(self) -> Vec3 {
        match self {
            Scale::Even(factor) => Vec3::splat(factor),
            Scale::Each(factors) => factors,
        }
    }
}

/// One value, or one for each place along the way.
#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
pub(crate) enum Along {
    Same(f32),
    Each(Vec<f32>),
}

impl Along {
    pub(crate) fn at(&self, share: f32) -> f32 {
        match self {
            Along::Same(value) => *value,
            Along::Each(values) if values.len() < 2 => values.first().copied().unwrap_or(0.0),
            Along::Each(values) => {
                let at = share.clamp(0.0, 1.0) * (values.len() - 1) as f32;
                let index = (at.floor() as usize).min(values.len() - 2);
                let share = at - index as f32;
                let smooth = share * share * (3.0 - 2.0 * share);
                values[index] + (values[index + 1] - values[index]) * smooth
            }
        }
    }
}

pub(crate) fn words(error: impl std::fmt::Display) -> String {
    error.to_string()
}
