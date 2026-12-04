use std::collections::BTreeMap;
use std::path::PathBuf;

use rikka_mmd::VmdCurve;
use rikka_spatial_audio::{Attenuation, DistanceModel};
use serde::{Deserialize, Serialize};

use crate::arrangement::Arrangement;
use crate::automation::SoundAutomation;
use crate::clip::{SoundClip, TIME_EPSILON};
use crate::error::{Error, Result};
use crate::fade::Fade;
use crate::id::ClipId;
use crate::key::SoundKey;
use crate::placement::{Placement, Rendering, Source, Spatial, Stereo};
use crate::setting::SoundSetting;
use crate::track::SoundTrack;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClipFile {
    media: PathBuf,
    media_length: f64,
    start: f64,
    source_in: f64,
    length: f64,
    gain_db: f32,
    fade_in: Fade,
    fade_out: Fade,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyFile {
    setting: String,
    frame: u32,
    value: f32,
    curve: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum DistanceModelFile {
    Inverse,
    Linear,
    Exponential,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AttenuationFile {
    model: DistanceModelFile,
    reference: f32,
    maximum: f32,
    rolloff: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StereoFile {
    attenuation: AttenuationFile,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpatialFile {
    source: Source,
    attenuation: AttenuationFile,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
enum PlacementFile {
    Stereo(StereoFile),
    Spatial(SpatialFile),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TrackFile {
    name: String,
    muted: bool,
    solo: bool,
    placement: PlacementFile,
    clips: Vec<ClipFile>,
    levels: BTreeMap<String, f32>,
    keys: Vec<KeyFile>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArrangementFile {
    rendering: Rendering,
    tracks: Vec<TrackFile>,
}

impl AttenuationFile {
    fn from_attenuation(attenuation: &Attenuation) -> Self {
        Self {
            model: match attenuation.model() {
                DistanceModel::Inverse => DistanceModelFile::Inverse,
                DistanceModel::Linear => DistanceModelFile::Linear,
                DistanceModel::Exponential => DistanceModelFile::Exponential,
            },
            reference: attenuation.reference_distance(),
            maximum: attenuation.maximum_distance(),
            rolloff: attenuation.rolloff(),
        }
    }

    fn attenuation(&self) -> Result<Attenuation> {
        let model = match self.model {
            DistanceModelFile::Inverse => DistanceModel::Inverse,
            DistanceModelFile::Linear => DistanceModel::Linear,
            DistanceModelFile::Exponential => DistanceModel::Exponential,
        };
        Attenuation::new(model, self.reference, self.maximum, self.rolloff)
            .map_err(|_| Error::InvalidPlacement)
    }
}

impl PlacementFile {
    fn from_placement(placement: &Placement) -> Self {
        match placement {
            Placement::Stereo(stereo) => Self::Stereo(StereoFile {
                attenuation: AttenuationFile::from_attenuation(&stereo.attenuation),
            }),
            Placement::Spatial(spatial) => Self::Spatial(SpatialFile {
                source: spatial.source.clone(),
                attenuation: AttenuationFile::from_attenuation(&spatial.attenuation),
            }),
        }
    }

    fn placement(&self) -> Result<Placement> {
        let placement = match self {
            Self::Stereo(stereo) => Placement::Stereo(Stereo {
                attenuation: stereo.attenuation.attenuation()?,
            }),
            Self::Spatial(spatial) => Placement::Spatial(Spatial {
                source: spatial.source.clone(),
                attenuation: spatial.attenuation.attenuation()?,
            }),
        };
        match placement.is_valid() {
            true => Ok(placement),
            false => Err(Error::InvalidPlacement),
        }
    }
}

impl TrackFile {
    #[must_use]
    pub fn from_track(track: &SoundTrack) -> Self {
        let automation = track.automation();
        Self {
            name: track.name().to_owned(),
            muted: track.is_muted(),
            solo: track.is_solo(),
            placement: PlacementFile::from_placement(track.placement()),
            clips: track
                .clips()
                .iter()
                .map(|clip| ClipFile {
                    media: clip.media().to_path_buf(),
                    media_length: clip.media_length(),
                    start: clip.start(),
                    source_in: clip.source_in(),
                    length: clip.length(),
                    gain_db: clip.gain_db(),
                    fade_in: clip.fade_in,
                    fade_out: clip.fade_out,
                })
                .collect(),
            levels: SoundSetting::ALL
                .iter()
                .map(|setting| (setting.id().to_owned(), automation.levels.get(*setting)))
                .collect(),
            keys: automation
                .tracks()
                .all_keys()
                .map(|key| KeyFile {
                    setting: key.setting.id().to_owned(),
                    frame: key.frame,
                    value: key.value,
                    curve: key.curve.to_bytes(),
                })
                .collect(),
        }
    }

    pub fn track(&self) -> Result<SoundTrack> {
        let mut track = SoundTrack::new(self.name.clone());
        track.muted = self.muted;
        track.solo = self.solo;
        track.placement = self.placement.placement()?;
        track.clips = self.clips()?;
        track.automation = self.automation()?;
        Ok(track)
    }

    fn clips(&self) -> Result<Vec<SoundClip>> {
        let mut clips = self
            .clips
            .iter()
            .zip(0..)
            .map(|(file, number)| {
                SoundClip {
                    id: ClipId(number),
                    media: file.media.clone(),
                    media_length: file.media_length,
                    start: file.start,
                    source_in: file.source_in,
                    length: file.length,
                    gain_db: file.gain_db,
                    fade_in: file.fade_in,
                    fade_out: file.fade_out,
                }
                .checked()
            })
            .collect::<Result<Vec<_>>>()?;
        clips.sort_by(|one, two| one.start.total_cmp(&two.start));
        let overlapping = clips
            .windows(2)
            .any(|pair| pair[1].start < pair[0].end() - TIME_EPSILON);
        match overlapping {
            true => Err(Error::Overlap(self.name.clone())),
            false => Ok(clips),
        }
    }

    fn automation(&self) -> Result<SoundAutomation> {
        let mut automation = SoundAutomation::default();
        for (id, level) in &self.levels {
            let setting =
                SoundSetting::named(id).ok_or_else(|| Error::UnknownSetting(id.clone()))?;
            if !setting.fits(*level) {
                return Err(Error::OutOfRange(id.clone()));
            }
            automation.levels.set(setting, *level);
        }
        for key in &self.keys {
            let setting = SoundSetting::named(&key.setting)
                .ok_or_else(|| Error::UnknownSetting(key.setting.clone()))?;
            if !setting.fits(key.value) {
                return Err(Error::InvalidKey {
                    setting: key.setting.clone(),
                    frame: key.frame,
                });
            }
            let replaced = automation.tracks_mut().insert(SoundKey {
                setting,
                frame: key.frame,
                value: key.value,
                curve: VmdCurve::from_bytes(key.curve),
            });
            if replaced.is_some() {
                return Err(Error::DuplicateKey {
                    setting: key.setting.clone(),
                    frame: key.frame,
                });
            }
        }
        Ok(automation)
    }
}

impl ArrangementFile {
    #[must_use]
    pub fn from_arrangement(arrangement: &Arrangement) -> Self {
        Self {
            rendering: arrangement.rendering(),
            tracks: arrangement
                .tracks()
                .iter()
                .map(|track| TrackFile::from_track(track))
                .collect(),
        }
    }

    pub fn arrangement(&self) -> Result<Arrangement> {
        let mut arrangement = Arrangement::default();
        arrangement.set_rendering(self.rendering);
        for file in &self.tracks {
            arrangement.adopt_track(file.track()?);
        }
        Ok(arrangement)
    }
}
