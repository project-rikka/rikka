use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::automation::SoundAutomation;
use crate::clip::{ClipEdge, SoundClip};
use crate::edit::ClipMove;
use crate::error::{Error, Result};
use crate::fade::Fade;
use crate::id::{ClipId, TrackId};
use crate::placement::{Placement, Rendering, Source};
use crate::track::SoundTrack;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Arrangement {
    tracks: Vec<Arc<SoundTrack>>,
    rendering: Rendering,
    next_track: u32,
    next_clip: u32,
}

impl Arrangement {
    #[must_use]
    pub fn tracks(&self) -> &[Arc<SoundTrack>] {
        &self.tracks
    }

    #[must_use]
    pub fn track(&self, id: TrackId) -> Option<&Arc<SoundTrack>> {
        self.tracks.iter().find(|track| track.id == id)
    }

    #[must_use]
    pub fn clip(&self, id: ClipId) -> Option<(&Arc<SoundTrack>, &SoundClip)> {
        self.tracks
            .iter()
            .find_map(|track| track.clip(id).map(|clip| (track, clip)))
    }

    #[must_use]
    pub fn rendering(&self) -> Rendering {
        self.rendering
    }

    pub fn set_rendering(&mut self, rendering: Rendering) {
        self.rendering = rendering;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    #[must_use]
    pub fn end(&self) -> f64 {
        self.tracks
            .iter()
            .map(|track| track.end())
            .fold(0.0, f64::max)
    }

    #[must_use]
    pub fn media(&self) -> BTreeSet<&Path> {
        self.tracks
            .iter()
            .flat_map(|track| track.clips.iter().map(SoundClip::media))
            .collect()
    }

    pub fn audible(&self) -> impl Iterator<Item = &Arc<SoundTrack>> {
        let soloing = self.is_soloing();
        self.tracks
            .iter()
            .filter(move |track| track.is_heard(soloing))
    }

    #[must_use]
    pub fn is_audible(&self, track: &SoundTrack) -> bool {
        track.is_heard(self.is_soloing())
    }

    fn is_soloing(&self) -> bool {
        self.tracks.iter().any(|track| track.solo)
    }

    pub fn map_media(&mut self, mut map: impl FnMut(&Path) -> PathBuf) {
        for track in &mut self.tracks {
            if track.clips.is_empty() {
                continue;
            }
            Arc::make_mut(track).map_media(&mut map);
        }
    }

    pub fn add_track(&mut self, name: impl Into<String>) -> TrackId {
        self.adopt_track(SoundTrack::new(name))
    }

    pub fn adopt_track(&mut self, mut track: SoundTrack) -> TrackId {
        track.id = self.fresh_track();
        for clip in &mut track.clips {
            clip.id = self.fresh_clip();
        }
        let id = track.id;
        self.tracks.push(Arc::new(track));
        id
    }

    pub fn replace_track(&mut self, mut track: SoundTrack) -> Result<()> {
        let index = self.track_index(track.id)?;
        let taken: BTreeSet<ClipId> = self
            .tracks
            .iter()
            .enumerate()
            .filter(|(at, _)| *at != index)
            .flat_map(|(_, other)| other.clips.iter().map(SoundClip::id))
            .collect();
        let mut seen = BTreeSet::new();
        for clip in &mut track.clips {
            let reusable =
                clip.id.0 < self.next_clip && !taken.contains(&clip.id) && seen.insert(clip.id);
            if !reusable {
                clip.id = self.fresh_clip();
            }
        }
        self.tracks[index] = Arc::new(track);
        Ok(())
    }

    pub fn remove_track(&mut self, id: TrackId) -> Result<Arc<SoundTrack>> {
        let index = self.track_index(id)?;
        Ok(self.tracks.remove(index))
    }

    pub fn move_track(&mut self, id: TrackId, index: usize) -> Result<()> {
        let from = self.track_index(id)?;
        let track = self.tracks.remove(from);
        let to = index.min(self.tracks.len());
        self.tracks.insert(to, track);
        Ok(())
    }

    pub fn rename_track(&mut self, id: TrackId, name: impl Into<String>) -> Result<()> {
        self.track_mut(id)?.name = name.into();
        Ok(())
    }

    pub fn set_muted(&mut self, id: TrackId, muted: bool) -> Result<()> {
        self.track_mut(id)?.muted = muted;
        Ok(())
    }

    pub fn set_solo(&mut self, id: TrackId, solo: bool) -> Result<()> {
        self.track_mut(id)?.solo = solo;
        Ok(())
    }

    pub fn set_placement(&mut self, id: TrackId, placement: Placement) -> Result<()> {
        if !placement.is_valid() {
            return Err(Error::InvalidPlacement);
        }
        self.track_mut(id)?.placement = placement;
        Ok(())
    }

    pub fn rename_accessory(&mut self, from: &str, to: &str) -> bool {
        let mut changed = false;
        for track in &mut self.tracks {
            let Placement::Spatial(spatial) = &track.placement else {
                continue;
            };
            if !matches!(&spatial.source, Source::Accessory { name } if name == from) {
                continue;
            }
            let held = Arc::make_mut(track);
            if let Placement::Spatial(spatial) = &mut held.placement {
                spatial.source = Source::Accessory {
                    name: to.to_owned(),
                };
                changed = true;
            }
        }
        changed
    }

    pub fn automation_mut(&mut self, id: TrackId) -> Result<&mut SoundAutomation> {
        Ok(&mut self.track_mut(id)?.automation)
    }

    pub fn place_clip(&mut self, track: TrackId, clip: SoundClip) -> Result<ClipId> {
        let index = self.track_index(track)?;
        let mut clip = clip.checked()?;
        clip.id = self.fresh_clip();
        let id = clip.id;
        self.overwrite(index, clip);
        Ok(id)
    }

    pub fn move_clip(&mut self, id: ClipId, track: TrackId, start: f64) -> Result<()> {
        self.move_clips(&[ClipMove {
            clip: id,
            track,
            start,
        }])
    }

    pub fn move_clips(&mut self, moves: &[ClipMove]) -> Result<()> {
        let moves = settled(moves);
        for moved in &moves {
            if !moved.start.is_finite() {
                return Err(Error::NotFinite);
            }
            if moved.start < 0.0 {
                return Err(Error::BeforeZero);
            }
            self.track_index(moved.track)?;
            let (_, clip) = self
                .clip(moved.clip)
                .ok_or(Error::UnknownClip(moved.clip))?;
            if moved.start + clip.length > SoundClip::LATEST_END {
                return Err(Error::TooLate);
            }
        }
        let mut lifted = Vec::with_capacity(moves.len());
        for moved in &moves {
            let (from, at) = self.clip_index(moved.clip)?;
            let mut clip = Arc::make_mut(&mut self.tracks[from]).clips.remove(at);
            clip.start = moved.start;
            lifted.push((moved.track, clip));
        }
        lifted.sort_by(|one, two| one.1.start.total_cmp(&two.1.start));
        for (track, clip) in lifted {
            let destination = self.track_index(track)?;
            self.overwrite(destination, clip);
        }
        Ok(())
    }

    pub fn trim_clip(&mut self, id: ClipId, edge: ClipEdge, time: f64) -> Result<f64> {
        if !time.is_finite() {
            return Err(Error::NotFinite);
        }
        let (track, at) = self.clip_index(id)?;
        let track = Arc::make_mut(&mut self.tracks[track]);
        let (before, after) = track.neighbours(at);
        let clip = &mut track.clips[at];
        let applied = match edge {
            ClipEdge::Start => {
                let earliest = before.max(clip.start - clip.source_in).max(0.0);
                let latest = clip.end() - SoundClip::SHORTEST;
                let applied = time.min(latest).max(earliest);
                clip.move_start(applied);
                applied
            }
            ClipEdge::End => {
                let earliest = clip.start + SoundClip::SHORTEST;
                let latest = after
                    .min(clip.start + clip.media_length - clip.source_in)
                    .min(SoundClip::LATEST_END);
                let applied = time.min(latest).max(earliest);
                clip.move_end(applied);
                applied
            }
        };
        clip.fit_fades(edge);
        Ok(applied)
    }

    pub fn split_clip(&mut self, id: ClipId, time: f64) -> Result<ClipId> {
        if !time.is_finite() {
            return Err(Error::NotFinite);
        }
        let (track, at) = self.clip_index(id)?;
        let clip = &self.tracks[track].clips[at];
        let inside =
            time >= clip.start + SoundClip::SHORTEST && time <= clip.end() - SoundClip::SHORTEST;
        if !inside {
            return Err(Error::OutsideClip(time));
        }
        let mut tail = clip.clone();
        tail.id = self.fresh_clip();
        tail.move_start(time);
        tail.fade_in = Fade::NONE;
        tail.fit_fades(ClipEdge::End);
        let tail_id = tail.id;
        let track = Arc::make_mut(&mut self.tracks[track]);
        let head = &mut track.clips[at];
        head.move_end(time);
        head.fade_out = Fade::NONE;
        head.fit_fades(ClipEdge::Start);
        track.clips.insert(at + 1, tail);
        Ok(tail_id)
    }

    pub fn remove_clip(&mut self, id: ClipId) -> Result<SoundClip> {
        let (track, at) = self.clip_index(id)?;
        Ok(Arc::make_mut(&mut self.tracks[track]).clips.remove(at))
    }

    pub fn set_fade(&mut self, id: ClipId, edge: ClipEdge, fade: Fade) -> Result<Fade> {
        if !fade.length.is_finite() {
            return Err(Error::NotFinite);
        }
        let clip = self.clip_mut(id)?;
        let room = clip.length - clip.fade(edge.opposite()).length;
        let fitted = fade.limited(room);
        *clip.fade_mut(edge) = fitted;
        Ok(fitted)
    }

    pub fn set_clip_gain(&mut self, id: ClipId, gain_db: f32) -> Result<()> {
        if !SoundClip::GAIN.contains(&gain_db) {
            return Err(Error::GainOutOfRange(gain_db));
        }
        self.clip_mut(id)?.gain_db = gain_db;
        Ok(())
    }

    fn overwrite(&mut self, index: usize, clip: SoundClip) {
        let mut next = self.next_clip;
        Arc::make_mut(&mut self.tracks[index]).overwrite(clip, || {
            let id = ClipId(next);
            next += 1;
            id
        });
        self.next_clip = next;
    }

    fn fresh_track(&mut self) -> TrackId {
        let id = TrackId(self.next_track);
        self.next_track += 1;
        id
    }

    fn fresh_clip(&mut self) -> ClipId {
        let id = ClipId(self.next_clip);
        self.next_clip += 1;
        id
    }

    pub(crate) fn track_index(&self, id: TrackId) -> Result<usize> {
        self.tracks
            .iter()
            .position(|track| track.id == id)
            .ok_or(Error::UnknownTrack(id))
    }

    fn track_mut(&mut self, id: TrackId) -> Result<&mut SoundTrack> {
        let index = self.track_index(id)?;
        Ok(Arc::make_mut(&mut self.tracks[index]))
    }

    fn clip_index(&self, id: ClipId) -> Result<(usize, usize)> {
        self.tracks
            .iter()
            .enumerate()
            .find_map(|(track, held)| held.index_of(id).map(|clip| (track, clip)))
            .ok_or(Error::UnknownClip(id))
    }

    fn clip_mut(&mut self, id: ClipId) -> Result<&mut SoundClip> {
        let (track, at) = self.clip_index(id)?;
        Ok(&mut Arc::make_mut(&mut self.tracks[track]).clips[at])
    }
}

fn settled(moves: &[ClipMove]) -> Vec<ClipMove> {
    let mut kept: Vec<ClipMove> = Vec::with_capacity(moves.len());
    for moved in moves {
        match kept.iter_mut().find(|other| other.clip == moved.clip) {
            Some(earlier) => *earlier = *moved,
            None => kept.push(*moved),
        }
    }
    kept
}
