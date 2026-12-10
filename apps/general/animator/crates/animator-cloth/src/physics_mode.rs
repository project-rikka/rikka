use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhysicsMode {
    #[default]
    Mesh,
    Bones,
}

impl PhysicsMode {
    pub const ALL: [PhysicsMode; 2] = [PhysicsMode::Mesh, PhysicsMode::Bones];

    #[must_use]
    pub fn id(self) -> &'static str {
        match self {
            PhysicsMode::Mesh => "mesh",
            PhysicsMode::Bones => "bones",
        }
    }

    #[must_use]
    pub fn named(id: &str) -> Option<PhysicsMode> {
        PhysicsMode::ALL.into_iter().find(|mode| mode.id() == id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FigurePhysics {
    pub mode: PhysicsMode,
    pub gravity: f32,
}

impl FigurePhysics {
    pub const GRAVITIES: RangeInclusive<f32> = 0.0..=2.0;
    pub const AUTHORED_GRAVITY: f32 = 1.0;

    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == FigurePhysics::default()
    }

    #[must_use]
    pub fn with_gravity(self, gravity: f32) -> FigurePhysics {
        FigurePhysics {
            gravity: gravity.clamp(*Self::GRAVITIES.start(), *Self::GRAVITIES.end()),
            ..self
        }
    }
}

impl Default for FigurePhysics {
    fn default() -> FigurePhysics {
        FigurePhysics {
            mode: PhysicsMode::Mesh,
            gravity: FigurePhysics::AUTHORED_GRAVITY,
        }
    }
}
