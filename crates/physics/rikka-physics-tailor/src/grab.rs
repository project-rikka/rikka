use std::sync::Arc;

use glam::Vec3;

use crate::asset::{Limb, PieceKey};
use crate::pick::ParticlePick;

pub const MAX_GRABS: usize = 16;

#[derive(Clone, Debug)]
pub struct Grab {
    pub id: u64,
    pub pick: Arc<ParticlePick>,
    pub point: Vec3,
    pub strength: f32,
}

/// What acts on one figure's cloth during a step, beyond its pose and the wind.
#[derive(Clone, Debug, Default)]
pub struct Handling {
    pub grabs: Vec<Grab>,
    pub touches: Vec<Touch>,
    pub fastenings: Vec<Fastening>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arm {
    Left,
    Right,
}

impl Arm {
    pub const ALL: [Arm; 2] = [Arm::Left, Arm::Right];

    #[must_use]
    pub fn limb(self) -> Limb {
        match self {
            Arm::Left => Limb::LeftArm,
            Arm::Right => Limb::RightArm,
        }
    }
}

/// An arm whose skin drags cloth along: `grip` runs from 0 (cloth slides off) to 1 (cloth sticks).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub arm: Arm,
    pub grip: f32,
}

/// How firmly a piece's seams follow the wearer: 1 is sewn on, 0 leaves the piece a free garment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fastening {
    pub piece: PieceKey,
    pub hold: f32,
}
