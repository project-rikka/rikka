use glam::Vec3;

use crate::animation::{AnimationId, Curve};
use crate::error::{Error, Result};
use crate::node::NodeId;

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: PropertyValue,
}

impl Property {
    pub fn new(name: impl Into<String>, value: impl Into<PropertyValue>) -> Self {
        Self {
            name: name.into(),
            value: value.into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Number(f32),
    Flag(bool),
    Text(String),
}

impl From<f32> for PropertyValue {
    fn from(number: f32) -> Self {
        Self::Number(number)
    }
}

impl From<bool> for PropertyValue {
    fn from(flag: bool) -> Self {
        Self::Flag(flag)
    }
}

impl From<String> for PropertyValue {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl From<&str> for PropertyValue {
    fn from(text: &str) -> Self {
        Self::Text(text.to_owned())
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switches {
    pub times: Vec<f32>,
    pub values: Vec<bool>,
}

impl Switches {
    #[must_use]
    pub fn at(&self, time: f32) -> Option<bool> {
        let first = *self.values.first()?;
        let passed = self.times.partition_point(|&key| key <= time);
        Some(match passed {
            0 => first,
            passed => self.values[passed - 1],
        })
    }

    #[must_use]
    pub fn duration(&self) -> f32 {
        self.times.last().copied().unwrap_or(0.0)
    }

    fn validate(&self, what: &str) -> Result<()> {
        if self.times.len() != self.values.len() {
            return Err(Error::Invalid(format!(
                "{what} has {} switch times and {} values",
                self.times.len(),
                self.values.len()
            )));
        }
        ascending(&self.times, what)
    }
}

#[derive(Clone, Debug)]
pub enum PropertyTrack {
    Visibility(Switches),
    LightColor(Curve<Vec3>),
    LightIntensity(Curve<f32>),
    LightRange(Curve<f32>),
    SpotInnerAngle(Curve<f32>),
    SpotOuterAngle(Curve<f32>),
    Number { name: String, curve: Curve<f32> },
    Flag { name: String, switches: Switches },
}

impl PropertyTrack {
    #[must_use]
    pub fn duration(&self) -> f32 {
        match self {
            Self::Visibility(switches) | Self::Flag { switches, .. } => switches.duration(),
            Self::LightColor(curve) => curve.duration(),
            Self::LightIntensity(curve)
            | Self::LightRange(curve)
            | Self::SpotInnerAngle(curve)
            | Self::SpotOuterAngle(curve)
            | Self::Number { curve, .. } => curve.duration(),
        }
    }

    #[must_use]
    pub fn times(&self) -> &[f32] {
        match self {
            Self::Visibility(switches) | Self::Flag { switches, .. } => &switches.times,
            Self::LightColor(curve) => &curve.times,
            Self::LightIntensity(curve)
            | Self::LightRange(curve)
            | Self::SpotInnerAngle(curve)
            | Self::SpotOuterAngle(curve)
            | Self::Number { curve, .. } => &curve.times,
        }
    }

    fn validate(&self, what: &str) -> Result<()> {
        match self {
            Self::Visibility(switches) | Self::Flag { switches, .. } => switches.validate(what),
            Self::LightColor(curve) => curve.validate(what),
            Self::LightIntensity(curve)
            | Self::LightRange(curve)
            | Self::SpotInnerAngle(curve)
            | Self::SpotOuterAngle(curve)
            | Self::Number { curve, .. } => curve.validate(what),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PropertyChannel {
    pub animation: AnimationId,
    pub target: NodeId,
    pub track: PropertyTrack,
}

impl PropertyChannel {
    pub(crate) fn validate(&self, animations: usize, nodes: usize) -> Result<()> {
        if self.animation.index() >= animations {
            return Err(Error::Invalid(format!(
                "property channel belongs to missing {}",
                self.animation
            )));
        }
        if self.target.index() >= nodes {
            return Err(Error::Invalid(format!(
                "property channel targets missing {}",
                self.target
            )));
        }
        self.track
            .validate(&format!("property channel of {}", self.target))
    }
}

fn ascending(times: &[f32], what: &str) -> Result<()> {
    if times.iter().any(|time| !time.is_finite()) {
        return Err(Error::Invalid(format!(
            "{what} has a switch time that is not finite"
        )));
    }
    match times.windows(2).all(|pair| pair[0] <= pair[1]) {
        true => Ok(()),
        false => Err(Error::Invalid(format!(
            "{what} has decreasing switch times"
        ))),
    }
}
