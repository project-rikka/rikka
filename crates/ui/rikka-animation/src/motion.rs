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

    #[must_use]
    pub fn launch_speed(self, distance: f32) -> f32 {
        match self {
            Self::Spring(spring) => spring.launch_speed(distance),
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
