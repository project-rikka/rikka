use std::collections::BTreeSet;

use crate::arrangement::Arrangement;
use crate::clip::{ClipEdge, SoundClip};
use crate::clipboard::ClipBoard;
use crate::error::Result;
use crate::fade::Fade;
use crate::id::{ClipId, TrackId};
use crate::placement::{Placement, Rendering};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClipMove {
    pub clip: ClipId,
    pub track: TrackId,
    pub start: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SoundEdit {
    AddTrack {
        name: String,
    },
    RemoveTrack(TrackId),
    MoveTrack {
        track: TrackId,
        index: usize,
    },
    RenameTrack {
        track: TrackId,
        name: String,
    },
    Mute {
        track: TrackId,
        muted: bool,
    },
    Solo {
        track: TrackId,
        solo: bool,
    },
    Place {
        track: TrackId,
        placement: Placement,
    },
    Render(Rendering),
    AddClip {
        track: TrackId,
        clip: SoundClip,
    },
    MoveClips(Vec<ClipMove>),
    TrimClip {
        clip: ClipId,
        edge: ClipEdge,
        time: f64,
    },
    SplitClips {
        clips: Vec<ClipId>,
        time: f64,
    },
    RemoveClips(Vec<ClipId>),
    PasteClips {
        board: ClipBoard,
        track: Option<TrackId>,
        at: f64,
    },
    Fade {
        clip: ClipId,
        edge: ClipEdge,
        fade: Fade,
    },
    ClipGain {
        clip: ClipId,
        gain_db: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Applied {
    Done,
    Track(TrackId),
    Clip(ClipId),
    Clips(Vec<ClipId>),
}

impl Arrangement {
    pub fn apply(&mut self, edit: &SoundEdit) -> Result<Applied> {
        Ok(match edit {
            SoundEdit::AddTrack { name } => Applied::Track(self.add_track(name.as_str())),
            SoundEdit::RemoveTrack(track) => {
                self.remove_track(*track)?;
                Applied::Done
            }
            SoundEdit::MoveTrack { track, index } => {
                self.move_track(*track, *index)?;
                Applied::Done
            }
            SoundEdit::RenameTrack { track, name } => {
                self.rename_track(*track, name.as_str())?;
                Applied::Done
            }
            SoundEdit::Mute { track, muted } => {
                self.set_muted(*track, *muted)?;
                Applied::Done
            }
            SoundEdit::Solo { track, solo } => {
                self.set_solo(*track, *solo)?;
                Applied::Done
            }
            SoundEdit::Place { track, placement } => {
                self.set_placement(*track, placement.clone())?;
                Applied::Done
            }
            SoundEdit::Render(rendering) => {
                self.set_rendering(*rendering);
                Applied::Done
            }
            SoundEdit::AddClip { track, clip } => {
                Applied::Clip(self.place_clip(*track, clip.clone())?)
            }
            SoundEdit::MoveClips(moves) => {
                self.move_clips(moves)?;
                Applied::Done
            }
            SoundEdit::TrimClip { clip, edge, time } => {
                self.trim_clip(*clip, *edge, *time)?;
                Applied::Done
            }
            SoundEdit::SplitClips { clips, time } => {
                let cut: Vec<ClipId> = distinct(clips)
                    .into_iter()
                    .filter(|clip| {
                        self.clip(*clip).is_some_and(|(_, held)| {
                            *time >= held.start() + SoundClip::SHORTEST
                                && *time <= held.end() - SoundClip::SHORTEST
                        })
                    })
                    .collect();
                let tails = cut
                    .into_iter()
                    .map(|clip| self.split_clip(clip, *time))
                    .collect::<Result<Vec<ClipId>>>()?;
                Applied::Clips(tails)
            }
            SoundEdit::RemoveClips(clips) => {
                for clip in distinct(clips) {
                    self.remove_clip(clip)?;
                }
                Applied::Done
            }
            SoundEdit::PasteClips { board, track, at } => {
                Applied::Clips(self.paste_clips(board, *track, *at)?)
            }
            SoundEdit::Fade { clip, edge, fade } => {
                self.set_fade(*clip, *edge, *fade)?;
                Applied::Done
            }
            SoundEdit::ClipGain { clip, gain_db } => {
                self.set_clip_gain(*clip, *gain_db)?;
                Applied::Done
            }
        })
    }
}

fn distinct(clips: &[ClipId]) -> BTreeSet<ClipId> {
    clips.iter().copied().collect()
}
