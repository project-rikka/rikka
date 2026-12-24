use glam::Quat;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use crate::value::words;

/// A side a figure is looked at from. Its left is where its left hand is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Front,
    Back,
    Left,
    Right,
    Top,
    Bottom,
    /// Between the front and the left, a little from above.
    Quarter,
}

impl Side {
    pub const NAMES: [(&'static str, Side); 7] = [
        ("front", Side::Front),
        ("back", Side::Back),
        ("left", Side::Left),
        ("right", Side::Right),
        ("top", Side::Top),
        ("bottom", Side::Bottom),
        ("quarter", Side::Quarter),
    ];
}

/// A direction to look from: degrees around the figure from its front towards its left, and
/// degrees upwards.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SightFrom {
    pub yaw: f32,
    pub pitch: f32,
}

impl From<Side> for SightFrom {
    fn from(side: Side) -> SightFrom {
        let (yaw, pitch) = match side {
            Side::Front => (0.0, 0.0),
            Side::Back => (180.0, 0.0),
            Side::Left => (90.0, 0.0),
            Side::Right => (-90.0, 0.0),
            Side::Top => (0.0, 90.0),
            Side::Bottom => (0.0, -90.0),
            Side::Quarter => (35.0, 12.0),
        };
        SightFrom { yaw, pitch }
    }
}

impl SightFrom {
    /// The turn of a viewer that looks along its negative z.
    #[must_use]
    pub fn turn(self) -> Quat {
        Quat::from_rotation_y(self.yaw.to_radians())
            * Quat::from_rotation_x(-self.pitch.to_radians())
    }
}

impl<'de> Deserialize<'de> for SightFrom {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<SightFrom, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Angles {
            yaw: f32,
            #[serde(default)]
            pitch: f32,
        }
        let read = |value: Value| -> Result<SightFrom, String> {
            Ok(match value {
                Value::String(_) => serde_json::from_value::<Side>(value).map_err(words)?.into(),
                value => {
                    let Angles { yaw, pitch } = serde_json::from_value(value).map_err(words)?;
                    SightFrom { yaw, pitch }
                }
            })
        };
        read(Value::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}
