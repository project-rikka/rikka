use std::ops::RangeInclusive;

use animator_prop::Anchor;
use rikka_spatial_audio::{Attenuation, DistanceModel, Panning};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub const DISTANCES: RangeInclusive<f32> = 0.01..=1000.0;
pub const ROLLOFFS: RangeInclusive<f32> = 0.0..=10.0;

const REFERENCE_DISTANCE: f32 = 1.0;
const MAXIMUM_DISTANCE: f32 = 100.0;
const ROLLOFF: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rendering {
    Headphones,
    #[default]
    Speakers,
}

impl Rendering {
    #[must_use]
    pub fn panning(self) -> Panning {
        match self {
            Self::Headphones => Panning::Hrtf,
            Self::Speakers => Panning::EqualPower,
        }
    }
}

#[must_use]
pub fn scene_attenuation() -> Attenuation {
    Attenuation::new(
        DistanceModel::Inverse,
        REFERENCE_DISTANCE,
        MAXIMUM_DISTANCE,
        ROLLOFF,
    )
    .unwrap_or(Attenuation::DEFAULT)
}

#[must_use]
pub fn fits_scene(attenuation: &Attenuation) -> bool {
    DISTANCES.contains(&attenuation.reference_distance())
        && DISTANCES.contains(&attenuation.maximum_distance())
        && ROLLOFFS.contains(&attenuation.rolloff())
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Source {
    Free,
    Bone(Anchor),
    Stage,
    Accessory { name: String },
}

impl Source {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        match self {
            Self::Free | Self::Stage => true,
            Self::Bone(anchor) => anchor.is_valid(),
            Self::Accessory { name } => !name.trim().is_empty(),
        }
    }

    #[must_use]
    pub fn is_attached(&self) -> bool {
        !matches!(self, Self::Free)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stereo {
    pub attenuation: Attenuation,
}

impl Default for Stereo {
    fn default() -> Self {
        Self {
            attenuation: scene_attenuation(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Spatial {
    pub source: Source,
    pub attenuation: Attenuation,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Placement {
    Stereo(Stereo),
    Spatial(Spatial),
}

impl Default for Placement {
    fn default() -> Self {
        Self::Stereo(Stereo::default())
    }
}

impl Placement {
    #[must_use]
    pub fn is_spatial(&self) -> bool {
        matches!(self, Self::Spatial(_))
    }

    #[must_use]
    pub fn attenuation(&self) -> &Attenuation {
        match self {
            Self::Stereo(stereo) => &stereo.attenuation,
            Self::Spatial(spatial) => &spatial.attenuation,
        }
    }

    #[must_use]
    pub fn source(&self) -> Option<&Source> {
        match self {
            Self::Stereo(_) => None,
            Self::Spatial(spatial) => Some(&spatial.source),
        }
    }

    #[must_use]
    pub fn to_stereo(&self) -> Self {
        Self::Stereo(Stereo {
            attenuation: *self.attenuation(),
        })
    }

    #[must_use]
    pub fn to_spatial(&self, source: Source) -> Self {
        Self::Spatial(Spatial {
            source,
            attenuation: *self.attenuation(),
        })
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        fits_scene(self.attenuation()) && self.source().is_none_or(Source::is_valid)
    }

    #[must_use]
    pub fn with_attenuation(&self, attenuation: Attenuation) -> Self {
        let mut placement = self.clone();
        match &mut placement {
            Self::Stereo(stereo) => stereo.attenuation = attenuation,
            Self::Spatial(spatial) => spatial.attenuation = attenuation,
        }
        placement
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AttenuationChange {
    pub model: Option<DistanceModel>,
    pub reference: Option<f32>,
    pub maximum: Option<f32>,
    pub rolloff: Option<f32>,
}

impl AttenuationChange {
    pub fn applied_to(&self, attenuation: &Attenuation) -> Result<Attenuation> {
        let reference = self.reference.unwrap_or(attenuation.reference_distance());
        let maximum = self
            .maximum
            .unwrap_or(attenuation.maximum_distance())
            .max(reference);
        let changed = Attenuation::new(
            self.model.unwrap_or(attenuation.model()),
            reference,
            maximum,
            self.rolloff.unwrap_or(attenuation.rolloff()),
        )
        .map_err(|_| Error::InvalidPlacement)?;
        match fits_scene(&changed) {
            true => Ok(changed),
            false => Err(Error::InvalidPlacement),
        }
    }
}
