use std::time::Duration;

use crate::duration::DurationToken;
use crate::easing::Easing;
use crate::scheme::Property;
use crate::spring::Spring;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub enum Motion {
    #[default]
    Standard,
    Expressive,
    Custom {
        easing: Easing,
        duration: DurationToken,
    },
    CustomSpring(Spring),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Spring(Spring),
    Tween {
        easing: Easing,
        duration: DurationToken,
    },
}

impl Curve {
    pub const fn duration(self) -> Option<DurationToken> {
        match self {
            Self::Tween { duration, .. } => Some(duration),
            Self::Spring(_) => None,
        }
    }

    /// The length of a tween token, for timers that wait for its motion to end.
    ///
    /// # Panics
    ///
    /// Panics when the curve is a spring, which has no fixed length; in a `const` item that is a
    /// compile error.
    pub const fn lasting(self) -> Duration {
        match self {
            Self::Tween { duration, .. } => duration.duration(),
            Self::Spring(_) => panic!("a timed motion must be a tween"),
        }
    }

    #[must_use]
    pub fn launch_speed(self, distance: f32) -> f32 {
        match self {
            Self::Spring(spring) => spring.launch_speed(distance),
            Self::Tween { .. } => 0.0,
        }
    }

    #[must_use]
    pub fn launch_distance(self, speed: f32) -> f32 {
        match self {
            Self::Spring(spring) => spring.launch_distance(speed),
            Self::Tween { .. } => 0.0,
        }
    }
}

impl Motion {
    pub const fn curve(self, property: Property) -> Curve {
        match self {
            Self::Standard => Curve::Spring(match property {
                Property::Spatial => Spring::DEFAULT_SPATIAL,
                Property::Effects => Spring::DEFAULT_EFFECTS,
            }),
            Self::Expressive => Curve::Spring(match property {
                Property::Spatial => Spring::DEFAULT_EXPRESSIVE,
                Property::Effects => Spring::DEFAULT_EFFECTS,
            }),
            Self::Custom { easing, duration } => Curve::Tween { easing, duration },
            Self::CustomSpring(spring) => Curve::Spring(spring),
        }
    }

    pub const fn enter(duration: DurationToken) -> Self {
        Self::Custom {
            easing: Easing::EmphasizedDecel,
            duration,
        }
    }

    pub const fn exit(duration: DurationToken) -> Self {
        Self::Custom {
            easing: Easing::EmphasizedAccel,
            duration,
        }
    }
}

impl From<Spring> for Motion {
    fn from(spring: Spring) -> Self {
        Self::CustomSpring(spring)
    }
}

impl From<Curve> for Motion {
    fn from(curve: Curve) -> Self {
        match curve {
            Curve::Spring(spring) => Self::CustomSpring(spring),
            Curve::Tween { easing, duration } => Self::Custom { easing, duration },
        }
    }
}
