use std::collections::BTreeSet;
use std::path::Path;

use crate::arrangement::Arrangement;
use crate::clip::SoundClip;
use crate::error::{Error, Result};
use crate::id::{ClipId, TrackId};

#[derive(Clone, Debug, PartialEq)]
pub struct ClipBoard {
    lanes: Vec<CopiedLane>,
    top: TrackId,
    start: f64,
    length: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct CopiedLane {
    name: String,
    clips: Vec<SoundClip>,
}

impl ClipBoard {
    #[must_use]
    pub fn copy(arrangement: &Arrangement, clips: &BTreeSet<ClipId>) -> Option<Self> {
        let tracks = arrangement.tracks();
        let copied = |track: usize| {
            tracks[track]
                .clips()
                .iter()
                .filter(|clip| clips.contains(&clip.id()))
        };
        let holding: Vec<usize> = (0..tracks.len())
            .filter(|track| copied(*track).next().is_some())
            .collect();
        let (first, last) = (*holding.first()?, *holding.last()?);
        let every = || (first..=last).flat_map(copied);
        let start = every().map(SoundClip::start).fold(f64::INFINITY, f64::min);
        let end = every()
            .map(SoundClip::end)
            .fold(f64::NEG_INFINITY, f64::max);
        let lanes = (first..=last)
            .map(|track| CopiedLane {
                name: tracks[track].name().to_owned(),
                clips: copied(track)
                    .map(|clip| {
                        let mut lifted = clip.clone();
                        lifted.start -= start;
                        lifted
                    })
                    .collect(),
            })
            .collect();
        Some(Self {
            lanes,
            top: tracks[first].id(),
            start,
            length: end - start,
        })
    }

    #[must_use]
    pub fn top(&self) -> TrackId {
        self.top
    }

    #[must_use]
    pub fn start(&self) -> f64 {
        self.start
    }

    #[must_use]
    pub fn end(&self) -> f64 {
        self.start + self.length
    }

    #[must_use]
    pub fn length(&self) -> f64 {
        self.length
    }

    #[must_use]
    pub fn lanes(&self) -> usize {
        self.lanes.len()
    }

    pub fn media(&self) -> impl Iterator<Item = &Path> {
        self.lanes
            .iter()
            .flat_map(|lane| lane.clips.iter().map(SoundClip::media))
    }
}

impl Arrangement {
    pub fn paste_clips(
        &mut self,
        board: &ClipBoard,
        track: Option<TrackId>,
        at: f64,
    ) -> Result<Vec<ClipId>> {
        if !at.is_finite() {
            return Err(Error::NotFinite);
        }
        if at < 0.0 {
            return Err(Error::BeforeZero);
        }
        let first = match track {
            Some(track) => self.track_index(track)?,
            None => self.tracks().len(),
        };
        let mut pasted = Vec::new();
        for (offset, lane) in board.lanes.iter().enumerate() {
            let destination = match self.tracks().get(first + offset) {
                Some(held) => held.id(),
                None => self.add_track(lane.name.as_str()),
            };
            for clip in &lane.clips {
                let start = at + clip.start;
                pasted.push(self.place_clip(destination, clip.clone().with_start(start))?);
            }
        }
        Ok(pasted)
    }
}
