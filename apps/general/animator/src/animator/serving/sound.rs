use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::PathBuf;

use animator_assistant::{SoundEdits, SoundMode, SoundOp, TrackRef};
use animator_cast::Subject;
use animator_edit::KeyKind;
use animator_sound::{
    Arrangement, Attenuation, AttenuationChange, ClipEdge, ClipId, ClipMove, DistanceModel, Fade,
    Placement, SoundClip, SoundEdit, SoundKey, SoundSetting, SoundTrack, Source, TrackId,
};
use rikka_app::prelude::*;
use rikka_model::mmd::VmdCurve;
use rikka_tool::Reply;
use serde_json::{Map, Value as Json, json};

use super::look::curve_of;
use super::{ReplySender, ServeError, ToolResult, round};
use crate::animator::Animator;
use crate::wording;

type Lengths = BTreeMap<PathBuf, f64>;

impl Animator {
    pub(super) fn read_sound(&self, frame: Option<u32>) -> Reply {
        let frame = self.frame_or_now(frame);
        let arrangement = self.cast.sound();
        let tracks: Vec<Json> = arrangement
            .tracks()
            .iter()
            .map(|track| describe_track(track, frame))
            .collect();
        Reply::json(&json!({
            "frame": frame,
            "rendering": arrangement.rendering(),
            "tracks": tracks,
        }))
    }

    pub(super) fn set_sound(&mut self, edits: SoundEdits, reply: ReplySender) {
        let files: Vec<PathBuf> = edits
            .ops
            .iter()
            .filter_map(SoundOp::file)
            .cloned()
            .collect();
        if files.is_empty() {
            let _ = reply.send(self.apply_sound_edits(&edits, &Lengths::new()));
            return;
        }
        let reply = Cell::new(Some(reply));
        spawn_blocking(
            move || {
                files
                    .into_iter()
                    .map(|path| {
                        let probed = animator_transport::probe(&path).map(|probe| probe.length);
                        (path, probed)
                    })
                    .collect::<Vec<_>>()
            },
            move |animator: &mut Animator,
                  probed: Vec<(PathBuf, animator_transport::Result<f64>)>| {
                let Some(reply) = reply.take() else {
                    return;
                };
                let mut lengths = Lengths::new();
                for (path, probed) in probed {
                    match probed {
                        Ok(length) => {
                            lengths.insert(path, length);
                        }
                        Err(error) => {
                            let _ = reply.send(Err(ServeError::UnreadableSound {
                                file: path.display().to_string(),
                                reason: error.to_string(),
                            }));
                            return;
                        }
                    }
                }
                animator.in_undo_group(|animator| {
                    let _ = reply.send(animator.apply_sound_edits(&edits, &lengths));
                });
            },
        );
    }

    fn apply_sound_edits(&mut self, edits: &SoundEdits, lengths: &Lengths) -> ToolResult {
        let mut after = (**self.cast.sound()).clone();
        if let Some(rendering) = edits.rendering {
            after.set_rendering(rendering);
        }
        let curve = self.fresh_curves().value(KeyKind::Sound);
        let mut touched = None;
        for op in &edits.ops {
            touched = apply_op(&mut after, op, lengths, curve)?.or(touched);
        }
        let subject = touched
            .or_else(|| after.tracks().first().map(|track| track.id()))
            .map_or(Subject::Camera, Subject::Sound);
        self.commit_sound(subject, after, None);
        Ok(self.read_sound(None))
    }
}

fn describe_track(track: &SoundTrack, frame: u32) -> Json {
    let automation = track.automation();
    let levels = automation.levels_at(frame as f32);
    let by_setting = |value: &dyn Fn(SoundSetting) -> Json| -> Map<String, Json> {
        SoundSetting::ALL
            .iter()
            .filter(|setting| setting.applies_to(track.placement()))
            .map(|setting| (setting.id().to_owned(), value(*setting)))
            .collect()
    };
    let keys: Map<String, Json> = SoundSetting::ALL
        .iter()
        .filter(|setting| !automation.tracks().keys(*setting).is_empty())
        .map(|setting| {
            let keys: Vec<Json> = automation
                .tracks()
                .keys(setting)
                .iter()
                .map(|key| {
                    json!({
                        "frame": key.frame,
                        "value": round(key.value),
                        "curve": curve_of(key.curve),
                    })
                })
                .collect();
            (setting.id().to_owned(), Json::Array(keys))
        })
        .collect();
    let clips: Vec<Json> = track
        .clips()
        .iter()
        .map(|clip| {
            json!({
                "id": clip.id().number(),
                "file": clip.media().display().to_string(),
                "start": seconds(clip.start()),
                "end": seconds(clip.end()),
                "source_in": seconds(clip.source_in()),
                "gain_db": round(clip.gain_db()),
                "fade_in": fade(clip.fade(ClipEdge::Start)),
                "fade_out": fade(clip.fade(ClipEdge::End)),
            })
        })
        .collect();
    let placement = track.placement();
    json!({
        "id": track.id().number(),
        "name": track.name(),
        "muted": track.is_muted(),
        "solo": track.is_solo(),
        "mode": match placement {
            Placement::Stereo(_) => "stereo",
            Placement::Spatial(_) => "spatial",
        },
        "source": placement.source(),
        "attenuation": describe_attenuation(placement.attenuation()),
        "values": by_setting(&|setting| round(levels.get(setting))),
        "resting": by_setting(&|setting| round(automation.levels.get(setting))),
        "keys": keys,
        "clips": clips,
    })
}

fn describe_attenuation(attenuation: &Attenuation) -> Json {
    json!({
        "model": match attenuation.model() {
            DistanceModel::Inverse => "inverse",
            DistanceModel::Linear => "linear",
            DistanceModel::Exponential => "exponential",
        },
        "reference": round(attenuation.reference_distance()),
        "maximum": round(attenuation.maximum_distance()),
        "rolloff": round(attenuation.rolloff()),
    })
}

fn seconds(time: f64) -> Json {
    round(time as f32)
}

fn fade(fade: Fade) -> Json {
    json!({ "length": seconds(fade.length), "shape": fade.shape })
}

fn track_of(arrangement: &Arrangement, track: &TrackRef) -> Result<TrackId, ServeError> {
    let found = match track {
        TrackRef::Id(id) => arrangement
            .tracks()
            .iter()
            .find(|held| held.id().number() == *id),
        TrackRef::Name(name) => arrangement.tracks().iter().find(|held| held.name() == name),
    };
    found
        .map(|held| held.id())
        .ok_or_else(|| ServeError::UnknownTrack {
            track: match track {
                TrackRef::Id(id) => id.to_string(),
                TrackRef::Name(name) => format!("\"{name}\""),
            },
            tracks: arrangement
                .tracks()
                .iter()
                .map(|held| format!("{} \"{}\"", held.id().number(), held.name()))
                .collect::<Vec<String>>()
                .join(", "),
        })
}

fn clip_of(arrangement: &Arrangement, clip: u32) -> Result<(TrackId, ClipId), ServeError> {
    arrangement
        .tracks()
        .iter()
        .find_map(|track| {
            track
                .clips()
                .iter()
                .find(|held| held.id().number() == clip)
                .map(|held| (track.id(), held.id()))
        })
        .ok_or(ServeError::UnknownClip { clip })
}

fn length_of(lengths: &Lengths, file: &PathBuf) -> Result<f64, ServeError> {
    lengths
        .get(file)
        .copied()
        .ok_or_else(|| ServeError::UnreadableSound {
            file: file.display().to_string(),
            reason: "it was not probed".to_owned(),
        })
}

fn apply_op(
    arrangement: &mut Arrangement,
    op: &SoundOp,
    lengths: &Lengths,
    curve: VmdCurve,
) -> Result<Option<TrackId>, ServeError> {
    let edit = |arrangement: &mut Arrangement, edit: SoundEdit| {
        arrangement.apply(&edit).map_err(ServeError::from)
    };
    Ok(Some(match op {
        SoundOp::AddTrack { name, file, at } => {
            let name = name
                .clone()
                .or_else(|| file.as_deref().map(wording::track_name))
                .unwrap_or_else(|| wording::fresh_track_name(arrangement.tracks().len()));
            let track = arrangement.add_track(name);
            if let Some(file) = file {
                let clip = SoundClip::new(file, length_of(lengths, file)?).with_start(*at);
                edit(arrangement, SoundEdit::AddClip { track, clip })?;
            }
            track
        }
        SoundOp::AddClip { track, file, at } => {
            let track = track_of(arrangement, track)?;
            let clip = SoundClip::new(file, length_of(lengths, file)?).with_start(*at);
            edit(arrangement, SoundEdit::AddClip { track, clip })?;
            track
        }
        SoundOp::MoveClip { clip, track, at } => {
            let (held, clip) = clip_of(arrangement, *clip)?;
            let track = match track {
                Some(track) => track_of(arrangement, track)?,
                None => held,
            };
            edit(
                arrangement,
                SoundEdit::MoveClips(vec![ClipMove {
                    clip,
                    track,
                    start: *at,
                }]),
            )?;
            track
        }
        SoundOp::TrimClip { clip, edge, at } => {
            let (track, clip) = clip_of(arrangement, *clip)?;
            edit(
                arrangement,
                SoundEdit::TrimClip {
                    clip,
                    edge: *edge,
                    time: *at,
                },
            )?;
            track
        }
        SoundOp::SplitClip { clip, at } => {
            let (track, clip) = clip_of(arrangement, *clip)?;
            arrangement.split_clip(clip, *at)?;
            track
        }
        SoundOp::RemoveClip { clip } => {
            let (track, clip) = clip_of(arrangement, *clip)?;
            edit(arrangement, SoundEdit::RemoveClips(vec![clip]))?;
            track
        }
        SoundOp::RemoveTrack { track } => {
            let track = track_of(arrangement, track)?;
            edit(arrangement, SoundEdit::RemoveTrack(track))?;
            return Ok(None);
        }
        SoundOp::SetTrack {
            track,
            name,
            muted,
            solo,
            mode,
            source,
            attenuation,
        } => {
            let track = track_of(arrangement, track)?;
            if let Some(name) = name {
                arrangement.rename_track(track, name.as_str())?;
            }
            if let Some(muted) = muted {
                arrangement.set_muted(track, *muted)?;
            }
            if let Some(solo) = solo {
                arrangement.set_solo(track, *solo)?;
            }
            let standing = arrangement
                .track(track)
                .map(|held| held.placement().clone())
                .unwrap_or_default();
            let placement = placed(&standing, *mode, source.clone(), attenuation)?;
            if placement != standing {
                arrangement.set_placement(track, placement)?;
            }
            track
        }
        SoundOp::Fade {
            clip,
            edge,
            length,
            shape,
        } => {
            let (track, clip) = clip_of(arrangement, *clip)?;
            let standing = arrangement
                .clip(clip)
                .map(|(_, held)| held.fade(*edge).shape)
                .unwrap_or_default();
            edit(
                arrangement,
                SoundEdit::Fade {
                    clip,
                    edge: *edge,
                    fade: Fade::new(*length, shape.unwrap_or(standing)),
                },
            )?;
            track
        }
        SoundOp::ClipGain { clip, gain_db } => {
            let (track, clip) = clip_of(arrangement, *clip)?;
            edit(
                arrangement,
                SoundEdit::ClipGain {
                    clip,
                    gain_db: *gain_db,
                },
            )?;
            track
        }
        SoundOp::Levels { track, values } => {
            let track = track_of(arrangement, track)?;
            let automation = arrangement.automation_mut(track)?;
            for (setting, value) in values {
                automation.levels.set(*setting, *value);
            }
            track
        }
        SoundOp::Key {
            track,
            frame,
            values,
            curve: given,
        } => {
            let track = track_of(arrangement, track)?;
            let tracks = arrangement.automation_mut(track)?.tracks_mut();
            for (setting, value) in values {
                let curve = given.unwrap_or_else(|| {
                    tracks
                        .key(setting, *frame)
                        .map_or(curve, |standing| standing.curve)
                });
                tracks.insert(SoundKey {
                    setting: *setting,
                    frame: *frame,
                    value: *value,
                    curve,
                });
            }
            track
        }
        SoundOp::ClearKeys { track, settings } => {
            let track = track_of(arrangement, track)?;
            arrangement
                .automation_mut(track)?
                .tracks_mut()
                .retain(|setting| !settings.contains(setting));
            track
        }
    }))
}

fn placed(
    standing: &Placement,
    mode: Option<SoundMode>,
    source: Option<Source>,
    change: &AttenuationChange,
) -> Result<Placement, ServeError> {
    let spatial = match mode {
        Some(SoundMode::Spatial) => true,
        Some(SoundMode::Stereo) => false,
        None => standing.is_spatial() || source.is_some(),
    };
    let placement = match spatial {
        true => standing.to_spatial(
            source
                .or_else(|| standing.source().cloned())
                .unwrap_or(Source::Free),
        ),
        false => standing.to_stereo(),
    };
    let attenuation = change.applied_to(placement.attenuation())?;
    Ok(placement.with_attenuation(attenuation))
}
