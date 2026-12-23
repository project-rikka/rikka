use std::ops::RangeInclusive;

use rikka_model_core::PartSlot;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "kebab-case")]
pub enum Drape {
    Hang(Grip),
    Lay,
    Drop,
}

impl Drape {
    pub fn validate(&self) -> Result<()> {
        match self {
            Self::Hang(grip) => grip.validate(),
            Self::Lay | Self::Drop => Ok(()),
        }
    }

    #[must_use]
    pub fn grip(&self) -> Option<Grip> {
        match self {
            Self::Hang(grip) => Some(*grip),
            Self::Lay | Self::Drop => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Grip {
    pub width: f32,
    pub depth: f32,
}

impl Grip {
    pub const WIDTHS: RangeInclusive<f32> = 0.02..=1.5;
    pub const DEPTHS: RangeInclusive<f32> = 0.005..=0.2;
    const SHOULDERS: Grip = Grip {
        width: 0.36,
        depth: 0.04,
    };
    const WAIST: Grip = Grip {
        width: 1.5,
        depth: 0.03,
    };

    #[must_use]
    pub fn for_slot(slot: PartSlot) -> Grip {
        match slot {
            PartSlot::Top | PartSlot::InnerTop => Self::SHOULDERS,
            PartSlot::Bottom
            | PartSlot::InnerBottom
            | PartSlot::Gloves
            | PartSlot::Legwear
            | PartSlot::Shoes
            | PartSlot::Accessories
            | PartSlot::Body
            | PartSlot::Face
            | PartSlot::Hair
            | PartSlot::Other => Self::WAIST,
        }
    }

    pub fn validate(&self) -> Result<()> {
        match Self::WIDTHS.contains(&self.width) && Self::DEPTHS.contains(&self.depth) {
            true => Ok(()),
            false => Err(Error::InvalidGrip),
        }
    }
}
