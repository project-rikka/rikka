use std::collections::BTreeSet;

use animator_sound::{
    Arrangement, ClipEdge, ClipId, ClipMove, Fade, SoundAutomation, SoundEdit, SoundKey,
    SoundSetting, TrackId,
};
use rikka_model::mmd::{FRAMES_PER_SECOND, VmdCurve};
use rikka_timeline::Band;
use rikka_types::{Point, Rect};
use rikka_ui::scroll::EdgeAxes;

use crate::geometry::{ClipPart, Frame, Target, hit, volume_at};
use crate::snap::Snap;

#[derive(Clone, Debug, PartialEq)]
pub enum VolumeEdit {
    Rest(f32),
    Add { frame: u32, value: f32 },
    Remove { frame: u32 },
    Move { from: u32, to: u32, value: f32 },
    Raise { frames: Vec<u32>, by: f32 },
}

impl VolumeEdit {
    pub fn apply(&self, automation: &mut SoundAutomation, curve: VmdCurve) {
        let range = SoundSetting::Volume.range();
        let clamp = |value: f32| value.clamp(*range.start(), *range.end());
        let tracks = automation.tracks_mut();
        match self {
            Self::Rest(value) => automation.levels.volume = clamp(*value),
            Self::Add { frame, value } => {
                tracks.insert(SoundKey {
                    setting: SoundSetting::Volume,
                    frame: *frame,
                    value: clamp(*value),
                    curve,
                });
            }
            Self::Remove { frame } => {
                tracks.remove(&SoundSetting::Volume, *frame);
            }
            Self::Move { from, to, value } => {
                if let Some(key) = tracks.remove(&SoundSetting::Volume, *from) {
                    tracks.insert(SoundKey {
                        frame: *to,
                        value: clamp(*value),
                        ..key
                    });
                }
            }
            Self::Raise { frames, by } => {
                for frame in frames {
                    if let Some(key) = tracks.key(&SoundSetting::Volume, *frame).copied() {
                        tracks.insert(SoundKey {
                            value: clamp(key.value + by),
                            ..key
                        });
                    }
                }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Sound(SoundEdit),
    Volume { track: TrackId, edit: VolumeEdit },
    Pick(BTreeSet<ClipId>),
}

impl Outcome {
    #[must_use]
    pub fn preview(&self, arrangement: &Arrangement) -> Option<Arrangement> {
        let mut shown = arrangement.clone();
        match self {
            Self::Sound(edit) => shown.apply(edit).ok()?,
            Self::Volume { track, edit } => {
                edit.apply(shown.automation_mut(*track).ok()?, VmdCurve::LINEAR);
                return Some(shown);
            }
            Self::Pick(_) => return None,
        };
        Some(shown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    clip: ClipId,
    track: usize,
    start: f64,
    length: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grip(Hold);

#[derive(Clone, Debug, PartialEq)]
enum Hold {
    Clips {
        grabbed: Held,
        held: Vec<Held>,
        anchor: f64,
        time: f64,
        tracks: isize,
    },
    Trim {
        clip: ClipId,
        edge: ClipEdge,
        time: f64,
    },
    Fade {
        clip: ClipId,
        edge: ClipEdge,
        fade: Fade,
        start: f64,
        end: f64,
    },
    Key {
        track: TrackId,
        from: u32,
        to: u32,
        value: f32,
    },
    Line {
        track: TrackId,
        index: usize,
        keys: Vec<u32>,
        start: f32,
        value: f32,
    },
    Box {
        from: Spot,
        to: Point,
        adding: bool,
        picked: BTreeSet<ClipId>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    time: f64,
    depth: f32,
}

impl Grip {
    #[must_use]
    pub fn press(
        frame: &Frame,
        arrangement: &Arrangement,
        picked: &BTreeSet<ClipId>,
        at: Point,
        adding: bool,
    ) -> Option<Self> {
        let target = hit(frame, arrangement, at);
        let tracks = arrangement.tracks();
        let index_of = |id: TrackId| tracks.iter().position(|track| track.id() == id);
        Some(Self(match target {
            Target::Clip {
                clip,
                part: ClipPart::Body,
                ..
            } => {
                let chosen: BTreeSet<ClipId> = match picked.contains(&clip) {
                    true => picked.clone(),
                    false => BTreeSet::from([clip]),
                };
                let held: Vec<Held> = chosen
                    .iter()
                    .filter_map(|id| {
                        let (track, held) = arrangement.clip(*id)?;
                        Some(Held {
                            clip: *id,
                            track: index_of(track.id())?,
                            start: held.start(),
                            length: held.length(),
                        })
                    })
                    .collect();
                let grabbed = *held.iter().find(|held| held.clip == clip)?;
                Hold::Clips {
                    grabbed,
                    held,
                    anchor: frame.time_at(at.x),
                    time: 0.0,
                    tracks: 0,
                }
            }
            Target::Clip {
                clip,
                part: ClipPart::Edge(edge),
                ..
            } => {
                let (_, held) = arrangement.clip(clip)?;
                let time = match edge {
                    ClipEdge::Start => held.start(),
                    ClipEdge::End => held.end(),
                };
                Hold::Trim { clip, edge, time }
            }
            Target::Clip {
                clip,
                part: ClipPart::Fade(edge),
                ..
            } => {
                let (_, held) = arrangement.clip(clip)?;
                Hold::Fade {
                    clip,
                    edge,
                    fade: held.fade(edge),
                    start: held.start(),
                    end: held.end(),
                }
            }
            Target::VolumeKey { track, frame: key } => {
                let value = arrangement
                    .track(track)?
                    .automation()
                    .tracks()
                    .key(&SoundSetting::Volume, key)?
                    .value;
                Hold::Key {
                    track,
                    from: key,
                    to: key,
                    value,
                }
            }
            Target::Volume { track, time } => {
                let index = index_of(track)?;
                let automation = arrangement.track(track)?.automation();
                let keys = automation.tracks().keys(&SoundSetting::Volume);
                let at_frame = (time * f64::from(FRAMES_PER_SECOND)) as f32;
                let before = keys.iter().rev().find(|key| key.frame as f32 <= at_frame);
                let after = keys.iter().find(|key| key.frame as f32 > at_frame);
                let around: Vec<u32> = before
                    .into_iter()
                    .chain(after)
                    .map(|key| key.frame)
                    .collect();
                let start = automation.value_at(SoundSetting::Volume, at_frame);
                Hold::Line {
                    track,
                    index,
                    keys: around,
                    start,
                    value: start,
                }
            }
            Target::Lane { .. } | Target::Empty => Hold::Box {
                from: Spot {
                    time: frame.time_at(at.x),
                    depth: frame.depth_at(at.y),
                },
                to: at,
                adding,
                picked: picked.clone(),
            },
        }))
    }

    #[must_use]
    pub fn moves_clips(&self) -> bool {
        matches!(self.0, Hold::Clips { .. })
    }

    #[must_use]
    pub fn edge_axes(&self) -> Option<EdgeAxes> {
        match self.0 {
            Hold::Clips { .. } | Hold::Box { .. } => Some(EdgeAxes::Both),
            Hold::Trim { .. } | Hold::Fade { .. } | Hold::Key { .. } => Some(EdgeAxes::Horizontal),
            Hold::Line { .. } => None,
        }
    }

    pub fn drag(&mut self, frame: &Frame, arrangement: &Arrangement, at: Point, snap: &Snap) {
        let count = arrangement.tracks().len();
        match &mut self.0 {
            Hold::Clips {
                grabbed,
                held,
                anchor,
                time,
                tracks,
            } => {
                let travelled = frame.time_at(at.x) - *anchor;
                let earliest = held
                    .iter()
                    .map(|held| held.start)
                    .fold(f64::INFINITY, f64::min);
                let wanted = snap.pull_span(grabbed.start + travelled, grabbed.length);
                *time = (wanted - grabbed.start).max(-earliest);
                let lowest = held.iter().map(|held| held.track).min().unwrap_or(0) as isize;
                let highest = held.iter().map(|held| held.track).max().unwrap_or(0) as isize;
                let over = frame.nearest_track(at.y, count) as isize;
                *tracks =
                    (over - grabbed.track as isize).clamp(-lowest, count as isize - 1 - highest);
            }
            Hold::Trim { time, .. } => *time = snap.pull(frame.time_at(at.x).max(0.0)),
            Hold::Fade {
                edge,
                fade,
                start,
                end,
                ..
            } => {
                let pointer = snap.pull(frame.time_at(at.x));
                fade.length = match edge {
                    ClipEdge::Start => pointer - *start,
                    ClipEdge::End => *end - pointer,
                }
                .clamp(0.0, *end - *start);
            }
            Hold::Key {
                track, to, value, ..
            } => {
                let Some(index) = arrangement
                    .tracks()
                    .iter()
                    .position(|held| held.id() == *track)
                else {
                    return;
                };
                let time = snap.pull(frame.time_at(at.x).max(0.0));
                *to = (time * f64::from(FRAMES_PER_SECOND)).round().max(0.0) as u32;
                *value = volume_at(frame.band(index), at.y);
            }
            Hold::Line { index, value, .. } => *value = volume_at(frame.band(*index), at.y),
            Hold::Box { to, .. } => *to = at,
        }
    }

    #[must_use]
    pub fn area(&self, frame: &Frame) -> Option<Rect> {
        match &self.0 {
            Hold::Box { from, to, .. } => Some(
                Band {
                    from: Point::new(frame.x_of(from.time), frame.y_at_depth(from.depth)),
                    to: *to,
                }
                .rect(),
            ),
            _ => None,
        }
    }

    #[must_use]
    pub fn outcome(&self, frame: &Frame, arrangement: &Arrangement) -> Option<Outcome> {
        Some(match &self.0 {
            Hold::Clips {
                held, time, tracks, ..
            } => {
                if *time == 0.0 && *tracks == 0 {
                    return None;
                }
                let lanes = arrangement.tracks();
                let moves = held
                    .iter()
                    .map(|held| {
                        let index = (held.track as isize + tracks) as usize;
                        Some(ClipMove {
                            clip: held.clip,
                            track: lanes.get(index)?.id(),
                            start: held.start + time,
                        })
                    })
                    .collect::<Option<Vec<ClipMove>>>()?;
                Outcome::Sound(SoundEdit::MoveClips(moves))
            }
            Hold::Trim { clip, edge, time } => {
                let (_, held) = arrangement.clip(*clip)?;
                let standing = match edge {
                    ClipEdge::Start => held.start(),
                    ClipEdge::End => held.end(),
                };
                if *time == standing {
                    return None;
                }
                Outcome::Sound(SoundEdit::TrimClip {
                    clip: *clip,
                    edge: *edge,
                    time: *time,
                })
            }
            Hold::Fade {
                clip, edge, fade, ..
            } => {
                let (_, held) = arrangement.clip(*clip)?;
                if held.fade(*edge) == *fade {
                    return None;
                }
                Outcome::Sound(SoundEdit::Fade {
                    clip: *clip,
                    edge: *edge,
                    fade: *fade,
                })
            }
            Hold::Key {
                track,
                from,
                to,
                value,
            } => {
                let standing = arrangement
                    .track(*track)?
                    .automation()
                    .tracks()
                    .key(&SoundSetting::Volume, *from)?
                    .value;
                if from == to && *value == standing {
                    return None;
                }
                Outcome::Volume {
                    track: *track,
                    edit: VolumeEdit::Move {
                        from: *from,
                        to: *to,
                        value: *value,
                    },
                }
            }
            Hold::Line {
                track,
                keys,
                start,
                value,
                ..
            } => {
                if value == start {
                    return None;
                }
                let edit = match keys.is_empty() {
                    true => VolumeEdit::Rest(*value),
                    false => VolumeEdit::Raise {
                        frames: keys.clone(),
                        by: value - start,
                    },
                };
                Outcome::Volume {
                    track: *track,
                    edit,
                }
            }
            Hold::Box { adding, picked, .. } => {
                let area = self.area(frame)?;
                let mut chosen = match adding {
                    true => picked.clone(),
                    false => BTreeSet::new(),
                };
                for (index, track) in arrangement.tracks().iter().enumerate() {
                    chosen.extend(
                        track
                            .clips()
                            .iter()
                            .filter(|clip| frame.clip(index, clip).touches(&area))
                            .map(|clip| clip.id()),
                    );
                }
                Outcome::Pick(chosen)
            }
        })
    }
}

#[must_use]
pub fn toggle_key(
    arrangement: &Arrangement,
    target: Target,
    frame: &Frame,
    at: Point,
) -> Option<Outcome> {
    match target {
        Target::VolumeKey { track, frame: key } => Some(Outcome::Volume {
            track,
            edit: VolumeEdit::Remove { frame: key },
        }),
        Target::Volume { track, time } => {
            let index = arrangement
                .tracks()
                .iter()
                .position(|held| held.id() == track)?;
            let key = (time * f64::from(FRAMES_PER_SECOND)).round().max(0.0) as u32;
            Some(Outcome::Volume {
                track,
                edit: VolumeEdit::Add {
                    frame: key,
                    value: volume_at(frame.band(index), at.y),
                },
            })
        }
        _ => None,
    }
}
