use std::collections::BTreeMap;
use std::path::PathBuf;

use animator_sound::{
    AttenuationChange, ClipEdge, DISTANCES, DistanceModel, FadeShape, ROLLOFFS, Rendering,
    SoundSetting, Source,
};
use rikka_mmd::VmdCurve;
use serde::Deserialize;
use serde_json::Value as Json;

use crate::argument_error::ArgumentError;
use crate::parse::{Parsed, curve, read, unknown, within};
use crate::vocabulary::sound_settings;

pub(crate) const OPS: [&str; 13] = [
    "add_track",
    "add_clip",
    "move_clip",
    "trim_clip",
    "split_clip",
    "remove_clip",
    "remove_track",
    "set_track",
    "fade",
    "clip_gain",
    "levels",
    "key",
    "clear_keys",
];

#[derive(Clone, Debug, PartialEq)]
pub enum TrackRef {
    Id(u32),
    Name(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundMode {
    Stereo,
    Spatial,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoundOp {
    AddTrack {
        name: Option<String>,
        file: Option<PathBuf>,
        at: f64,
    },
    AddClip {
        track: TrackRef,
        file: PathBuf,
        at: f64,
    },
    MoveClip {
        clip: u32,
        track: Option<TrackRef>,
        at: f64,
    },
    TrimClip {
        clip: u32,
        edge: ClipEdge,
        at: f64,
    },
    SplitClip {
        clip: u32,
        at: f64,
    },
    RemoveClip {
        clip: u32,
    },
    RemoveTrack {
        track: TrackRef,
    },
    SetTrack {
        track: TrackRef,
        name: Option<String>,
        muted: Option<bool>,
        solo: Option<bool>,
        mode: Option<SoundMode>,
        source: Option<Source>,
        attenuation: AttenuationChange,
    },
    Fade {
        clip: u32,
        edge: ClipEdge,
        length: f64,
        shape: Option<FadeShape>,
    },
    ClipGain {
        clip: u32,
        gain_db: f32,
    },
    Levels {
        track: TrackRef,
        values: Vec<(SoundSetting, f32)>,
    },
    Key {
        track: TrackRef,
        frame: u32,
        values: Vec<(SoundSetting, f32)>,
        curve: Option<VmdCurve>,
    },
    ClearKeys {
        track: TrackRef,
        settings: Vec<SoundSetting>,
    },
}

impl SoundOp {
    #[must_use]
    pub fn file(&self) -> Option<&PathBuf> {
        match self {
            Self::AddTrack { file, .. } => file.as_ref(),
            Self::AddClip { file, .. } => Some(file),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundEdits {
    pub rendering: Option<Rendering>,
    pub ops: Vec<SoundOp>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SoundArgs {
    #[serde(default)]
    frame: Option<u32>,
}

pub(crate) fn sound(input: Json) -> Parsed<crate::request::ToolRequest> {
    let args: SoundArgs = read(input)?;
    Ok(crate::request::ToolRequest::Sound { frame: args.frame })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetSoundArgs {
    #[serde(default)]
    rendering: Option<Rendering>,
    #[serde(default)]
    edits: Vec<OpArgs>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TrackArg {
    Id(u32),
    Name(String),
}

impl From<TrackArg> for TrackRef {
    fn from(track: TrackArg) -> Self {
        match track {
            TrackArg::Id(id) => Self::Id(id),
            TrackArg::Name(name) => Self::Name(name),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum EdgeArg {
    Start,
    End,
}

impl From<EdgeArg> for ClipEdge {
    fn from(edge: EdgeArg) -> Self {
        match edge {
            EdgeArg::Start => Self::Start,
            EdgeArg::End => Self::End,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ModeArg {
    Stereo,
    Spatial,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ModelArg {
    Inverse,
    Linear,
    Exponential,
}

impl From<ModelArg> for DistanceModel {
    fn from(model: ModelArg) -> Self {
        match model {
            ModelArg::Inverse => Self::Inverse,
            ModelArg::Linear => Self::Linear,
            ModelArg::Exponential => Self::Exponential,
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct AttenuationArgs {
    #[serde(default)]
    model: Option<ModelArg>,
    #[serde(default)]
    reference: Option<f32>,
    #[serde(default)]
    maximum: Option<f32>,
    #[serde(default)]
    rolloff: Option<f32>,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum OpArgs {
    AddTrack {
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        file: Option<PathBuf>,
        #[serde(default)]
        at: f64,
    },
    AddClip {
        track: TrackArg,
        file: PathBuf,
        #[serde(default)]
        at: f64,
    },
    MoveClip {
        clip: u32,
        #[serde(default)]
        track: Option<TrackArg>,
        at: f64,
    },
    TrimClip {
        clip: u32,
        edge: EdgeArg,
        at: f64,
    },
    SplitClip {
        clip: u32,
        at: f64,
    },
    RemoveClip {
        clip: u32,
    },
    RemoveTrack {
        track: TrackArg,
    },
    SetTrack {
        track: TrackArg,
        #[serde(default)]
        name: Option<String>,
        #[serde(default)]
        muted: Option<bool>,
        #[serde(default)]
        solo: Option<bool>,
        #[serde(default)]
        mode: Option<ModeArg>,
        #[serde(default)]
        source: Option<Source>,
        #[serde(default)]
        attenuation: AttenuationArgs,
    },
    Fade {
        clip: u32,
        edge: EdgeArg,
        length: f64,
        #[serde(default)]
        shape: Option<FadeShape>,
    },
    ClipGain {
        clip: u32,
        gain_db: f32,
    },
    Levels {
        track: TrackArg,
        values: BTreeMap<String, f32>,
    },
    Key {
        track: TrackArg,
        frame: u32,
        values: BTreeMap<String, f32>,
        #[serde(default)]
        curve: Option<Json>,
    },
    ClearKeys {
        track: TrackArg,
        settings: Vec<String>,
    },
}

pub(crate) fn set_sound(input: Json) -> Parsed<crate::request::ToolRequest> {
    let args: SetSoundArgs = read(input)?;
    if args.rendering.is_none() && args.edits.is_empty() {
        return Err(ArgumentError::Empty {
            expected: "a `rendering` or `edits`",
        });
    }
    let ops = args
        .edits
        .into_iter()
        .enumerate()
        .map(|(edit, op)| {
            op_of(op).map_err(|source| ArgumentError::AtEdit {
                edit,
                source: Box::new(source),
            })
        })
        .collect::<Parsed<Vec<SoundOp>>>()?;
    Ok(crate::request::ToolRequest::SetSound(SoundEdits {
        rendering: args.rendering,
        ops,
    }))
}

fn seconds(value: f64, what: &str) -> Parsed<f64> {
    within(value as f32, 0.0, f32::MAX, what).map(|_| value)
}

fn op_of(op: OpArgs) -> Parsed<SoundOp> {
    Ok(match op {
        OpArgs::AddTrack { name, file, at } => SoundOp::AddTrack {
            name,
            file,
            at: seconds(at, "at")?,
        },
        OpArgs::AddClip { track, file, at } => SoundOp::AddClip {
            track: track.into(),
            file,
            at: seconds(at, "at")?,
        },
        OpArgs::MoveClip { clip, track, at } => SoundOp::MoveClip {
            clip,
            track: track.map(TrackRef::from),
            at: seconds(at, "at")?,
        },
        OpArgs::TrimClip { clip, edge, at } => SoundOp::TrimClip {
            clip,
            edge: edge.into(),
            at: seconds(at, "at")?,
        },
        OpArgs::SplitClip { clip, at } => SoundOp::SplitClip {
            clip,
            at: seconds(at, "at")?,
        },
        OpArgs::RemoveClip { clip } => SoundOp::RemoveClip { clip },
        OpArgs::RemoveTrack { track } => SoundOp::RemoveTrack {
            track: track.into(),
        },
        OpArgs::SetTrack {
            track,
            name,
            muted,
            solo,
            mode,
            source,
            attenuation,
        } => SoundOp::SetTrack {
            track: track.into(),
            name,
            muted,
            solo,
            mode: mode.map(|mode| match mode {
                ModeArg::Stereo => SoundMode::Stereo,
                ModeArg::Spatial => SoundMode::Spatial,
            }),
            source,
            attenuation: attenuation_of(attenuation)?,
        },
        OpArgs::Fade {
            clip,
            edge,
            length,
            shape,
        } => SoundOp::Fade {
            clip,
            edge: edge.into(),
            length: seconds(length, "length")?,
            shape,
        },
        OpArgs::ClipGain { clip, gain_db } => {
            let range = animator_sound::SoundClip::GAIN;
            SoundOp::ClipGain {
                clip,
                gain_db: within(gain_db, *range.start(), *range.end(), "gain_db")?,
            }
        }
        OpArgs::Levels { track, values } => SoundOp::Levels {
            track: track.into(),
            values: levels(&values)?,
        },
        OpArgs::Key {
            track,
            frame,
            values,
            curve: shape,
        } => {
            let at = ArgumentError::at_frame(frame);
            if values.is_empty() {
                return Err(at(ArgumentError::Empty {
                    expected: "setting values for the key",
                }));
            }
            SoundOp::Key {
                track: track.into(),
                frame,
                values: levels(&values).map_err(&at)?,
                curve: shape.as_ref().map(curve).transpose().map_err(&at)?,
            }
        }
        OpArgs::ClearKeys { track, settings } => SoundOp::ClearKeys {
            track: track.into(),
            settings: settings
                .iter()
                .map(|name| setting(name))
                .collect::<Parsed<Vec<SoundSetting>>>()?,
        },
    })
}

fn attenuation_of(args: AttenuationArgs) -> Parsed<AttenuationChange> {
    let distance = |value: Option<f32>, what: &str| {
        value
            .map(|value| within(value, *DISTANCES.start(), *DISTANCES.end(), what))
            .transpose()
    };
    Ok(AttenuationChange {
        model: args.model.map(DistanceModel::from),
        reference: distance(args.reference, "reference")?,
        maximum: distance(args.maximum, "maximum")?,
        rolloff: args
            .rolloff
            .map(|value| within(value, *ROLLOFFS.start(), *ROLLOFFS.end(), "rolloff"))
            .transpose()?,
    })
}

fn setting(name: &str) -> Parsed<SoundSetting> {
    SoundSetting::named(name).ok_or_else(|| {
        unknown(
            "sound setting",
            name,
            format!("the settings are {}", sound_settings()),
        )
    })
}

fn levels(values: &BTreeMap<String, f32>) -> Parsed<Vec<(SoundSetting, f32)>> {
    values
        .iter()
        .map(|(name, value)| {
            let setting = setting(name)?;
            let range = setting.range();
            Ok((setting, within(*value, *range.start(), *range.end(), name)?))
        })
        .collect()
}
