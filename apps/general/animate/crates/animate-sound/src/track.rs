use std::path::{Path, PathBuf};

use crate::automation::SoundAutomation;
use crate::clip::{ClipEdge, SoundClip, TIME_EPSILON};
use crate::fade::Fade;
use crate::id::{ClipId, TrackId};
use crate::levels::SoundLevels;
use crate::placement::Placement;

#[derive(Clone, Debug, PartialEq)]
pub struct SoundTrack {
    pub(crate) id: TrackId,
    pub(crate) name: String,
    pub(crate) muted: bool,
    pub(crate) solo: bool,
    pub(crate) placement: Placement,
    pub(crate) clips: Vec<SoundClip>,
    pub(crate) automation: SoundAutomation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment<'a> {
    pub clip: &'a SoundClip,
    pub start: f64,
    pub end: f64,
    pub source: f64,
}

impl SoundTrack {
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            id: TrackId(0),
            name: name.into(),
            muted: false,
            solo: false,
            placement: Placement::default(),
            clips: Vec::new(),
            automation: SoundAutomation::default(),
        }
    }

    #[must_use]
    pub fn id(&self) -> TrackId {
        self.id
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn is_muted(&self) -> bool {
        self.muted
    }

    #[must_use]
    pub fn is_solo(&self) -> bool {
        self.solo
    }

    pub(crate) fn is_heard(&self, soloing: bool) -> bool {
        !self.muted && (!soloing || self.solo)
    }

    #[must_use]
    pub fn placement(&self) -> &Placement {
        &self.placement
    }

    #[must_use]
    pub fn clips(&self) -> &[SoundClip] {
        &self.clips
    }

    #[must_use]
    pub fn clip(&self, id: ClipId) -> Option<&SoundClip> {
        self.clips.iter().find(|clip| clip.id == id)
    }

    #[must_use]
    pub fn clip_at(&self, time: f64) -> Option<&SoundClip> {
        let after = self.clips.partition_point(|clip| clip.end() <= time);
        self.clips.get(after).filter(|clip| clip.contains(time))
    }

    #[must_use]
    pub fn automation(&self) -> &SoundAutomation {
        &self.automation
    }

    pub fn automation_mut(&mut self) -> &mut SoundAutomation {
        &mut self.automation
    }

    #[must_use]
    pub fn end(&self) -> f64 {
        self.clips.last().map_or(0.0, SoundClip::end)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.clips.is_empty() && self.automation.is_empty()
    }

    pub fn segments(&self, start: f64, end: f64) -> impl Iterator<Item = Segment<'_>> {
        let first = self.clips.partition_point(|clip| clip.end() <= start);
        self.clips[first..]
            .iter()
            .take_while(move |clip| clip.start < end)
            .map(move |clip| {
                let from = clip.start.max(start);
                Segment {
                    clip,
                    start: from,
                    end: clip.end().min(end),
                    source: clip.source_at(from),
                }
            })
    }

    #[must_use]
    pub fn levels_at_time(&self, time: f64) -> SoundLevels {
        self.automation.levels_at_time(time)
    }

    pub fn map_media(&mut self, mut map: impl FnMut(&Path) -> PathBuf) {
        for clip in &mut self.clips {
            clip.media = map(&clip.media);
        }
    }

    pub(crate) fn index_of(&self, id: ClipId) -> Option<usize> {
        self.clips.iter().position(|clip| clip.id == id)
    }

    pub(crate) fn neighbours(&self, index: usize) -> (f64, f64) {
        let before = index
            .checked_sub(1)
            .map_or(0.0, |previous| self.clips[previous].end());
        let after = self
            .clips
            .get(index + 1)
            .map_or(f64::INFINITY, |next| next.start);
        (before, after)
    }

    pub(crate) fn overwrite(&mut self, clip: SoundClip, mut fresh: impl FnMut() -> ClipId) {
        let (start, end) = (clip.start, clip.end());
        let mut kept = Vec::with_capacity(self.clips.len() + 2);
        for existing in self.clips.drain(..) {
            let before = existing.end() <= start + TIME_EPSILON;
            let after = existing.start >= end - TIME_EPSILON;
            if before || after {
                kept.push(existing);
                continue;
            }
            if existing.start < start {
                let mut head = existing.clone();
                head.move_end(start);
                head.fade_out = Fade::NONE;
                head.fit_fades(ClipEdge::Start);
                kept.push(head);
            }
            if existing.end() > end {
                let mut tail = existing.clone();
                if existing.start < start {
                    tail.id = fresh();
                }
                tail.move_start(end);
                tail.fade_in = Fade::NONE;
                tail.fit_fades(ClipEdge::End);
                kept.push(tail);
            }
        }
        kept.retain(|piece| piece.length >= SoundClip::SHORTEST - TIME_EPSILON);
        let at = kept.partition_point(|existing| existing.start < start);
        kept.insert(at, clip);
        self.clips = kept;
    }
}
