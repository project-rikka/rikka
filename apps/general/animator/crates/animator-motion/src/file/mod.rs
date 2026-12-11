mod check;
mod cut;
mod detail;
mod human;
mod outside;

use animator_hold::HoldFile;
use animator_track::{Keyframe, Tracks};
use animator_wardrobe::OutfitFile;
use serde::{Deserialize, Serialize};

use crate::camera::CameraMotion;
use crate::error::{Error, Result};
use crate::take::Take;

use cut::CutFile;
use detail::{CameraKeyFile, DetailFile, MorphFile};
use human::HumanFile;
use outside::{FollowFile, OutsideParentFile};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TakeFile {
    human: Option<HumanFile>,
    detail: DetailFile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    outside_parents: Vec<OutsideParentFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    morphs: Vec<MorphFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    holds: Vec<HoldFile>,
    #[serde(default, skip_serializing_if = "OutfitFile::is_empty")]
    outfit: OutfitFile,
}

impl TakeFile {
    #[must_use]
    pub fn from_take(take: &Take) -> Self {
        Self {
            human: take.human.as_ref().map(HumanFile::from_motion),
            detail: DetailFile::from_take(take),
            outside_parents: take
                .outside_parents
                .all_keys()
                .map(OutsideParentFile::from_key)
                .collect(),
            morphs: take.morphs.all_keys().map(MorphFile::from_key).collect(),
            holds: HoldFile::from_holds(&take.holds),
            outfit: OutfitFile::from_outfit(&take.outfit),
        }
    }

    pub fn take(self) -> Result<Take> {
        let (bones, switches) = self.detail.tracks()?;
        Ok(Take {
            human: self.human.map(HumanFile::motion).transpose()?,
            bones,
            switches,
            outside_parents: tracks_of(
                self.outside_parents.into_iter().map(OutsideParentFile::key),
                OutsideParentFile::track,
            )?,
            morphs: tracks_of(self.morphs.into_iter().map(MorphFile::key), |key| {
                key.morph.clone()
            })?,
            holds: HoldFile::holds(&self.holds)?,
            outfit: self.outfit.outfit()?,
        })
    }
}

fn tracks_of<K: Keyframe>(
    keys: impl IntoIterator<Item = Result<K>>,
    track: impl Fn(&K) -> String,
) -> Result<Tracks<K>> {
    let mut tracks = Tracks::default();
    for key in keys {
        if let Some(repeated) = tracks.insert(key?) {
            return Err(Error::Repeated {
                track: track(&repeated),
                frame: repeated.frame(),
            });
        }
    }
    Ok(tracks)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraFile {
    cameras: Vec<CameraKeyFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    follows: Vec<FollowFile>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    cuts: Vec<CutFile>,
}

impl CameraFile {
    #[must_use]
    pub fn from_motion(motion: &CameraMotion) -> Self {
        Self {
            cameras: motion
                .keys()
                .iter()
                .map(CameraKeyFile::from_frame)
                .collect(),
            follows: motion
                .follows()
                .all_keys()
                .map(FollowFile::from_key)
                .collect(),
            cuts: motion.cuts().all_keys().map(CutFile::from_key).collect(),
        }
    }

    pub fn motion(&self) -> Result<CameraMotion> {
        let keys = tracks_of(self.cameras.iter().map(CameraKeyFile::frame), |_| {
            detail::CAMERA.to_owned()
        })?;
        let mut motion: CameraMotion = keys.all_keys().copied().collect();
        *motion.follows_mut() = tracks_of(self.follows.iter().map(FollowFile::key), |_| {
            FollowFile::track()
        })?;
        *motion.cuts_mut() = tracks_of(self.cuts.iter().map(CutFile::key), |_| CutFile::track())?;
        Ok(motion)
    }
}
