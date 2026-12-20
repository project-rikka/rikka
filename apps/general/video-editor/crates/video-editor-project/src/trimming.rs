use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use crate::clip::{Clip, ClipId, Source};
use crate::edit::Applied;
use crate::error::{Error, Result};
use crate::project::{Edge, Project};
use crate::transitions::EditPoint;

const ENDLESS: i64 = i64::MAX / 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joint {
    pub layer: usize,
    pub at: i64,
    pub out: Option<ClipId>,
    pub into: Option<ClipId>,
}

impl Clip {
    fn head_reach(&self) -> i64 {
        match &self.source {
            Source::Footage { source_in, .. } => (*source_in as f64 / self.speed()).floor() as i64,
            Source::Graphic(_) | Source::Region(_) | Source::Camera(_) => ENDLESS,
        }
    }

    fn tail_reach(&self, media_frames: i64) -> i64 {
        match &self.source {
            Source::Footage { source_in, .. } => {
                ((media_frames - source_in) as f64 / self.speed()).floor() as i64 - self.length
            }
            Source::Graphic(_) | Source::Region(_) | Source::Camera(_) => ENDLESS,
        }
    }
}

impl Project {
    #[must_use]
    pub fn joint(&self, edit_point: EditPoint) -> Option<Joint> {
        let (layer, clip) = self.locate(edit_point.clip)?;
        let clips = &self.layers[layer].clips;
        let index = clips.iter().position(|other| other.id == clip.id)?;
        let (out, into, at) = match edit_point.edge {
            Edge::Head => {
                let before = index
                    .checked_sub(1)
                    .map(|before| &clips[before])
                    .filter(|before| before.end() == clip.start);
                (before.map(|before| before.id), Some(clip.id), clip.start)
            }
            Edge::Tail => {
                let after = clips
                    .get(index + 1)
                    .filter(|after| after.start == clip.end());
                (Some(clip.id), after.map(|after| after.id), clip.end())
            }
        };
        Some(Joint {
            layer,
            at,
            out,
            into,
        })
    }

    #[must_use]
    pub fn ripple_limits(&self, clips: &[ClipId], edge: Edge) -> RangeInclusive<i64> {
        let mut least = -ENDLESS;
        let mut most = ENDLESS;
        let mut point = None;
        let mut layers = Vec::with_capacity(clips.len());
        for id in clips {
            let Some((layer, clip)) = self.locate(*id) else {
                return 0..=0;
            };
            let media = clip.media().map_or(0, |media| self.media_frames(media));
            let (own_least, own_most, at) = match edge {
                Edge::Head => (-clip.head_reach(), clip.length - 1, clip.start),
                Edge::Tail => (1 - clip.length, clip.tail_reach(media), clip.end()),
            };
            if point.is_some_and(|point| point != at) {
                return 0..=0;
            }
            point = Some(at);
            layers.push(layer);
            least = least.max(own_least);
            most = most.min(own_most);
        }
        let Some(point) = point else {
            return 0..=0;
        };
        let room = self
            .layers
            .iter()
            .enumerate()
            .filter(|(index, other)| !layers.contains(index) && !other.locked)
            .filter_map(|(_, other)| other.room_before(point))
            .min()
            .unwrap_or(ENDLESS);
        match edge {
            Edge::Head => most = most.min(room),
            Edge::Tail => least = least.max(-room),
        }
        range_between(least, most)
    }

    #[must_use]
    pub fn roll_limits(&self, edit_points: &[EditPoint]) -> RangeInclusive<i64> {
        let mut least = -ENDLESS;
        let mut most = ENDLESS;
        let mut point = None;
        for edit_point in edit_points {
            let Some(joint) = self.joint(*edit_point) else {
                return 0..=0;
            };
            if point.is_some_and(|point| point != joint.at) {
                return 0..=0;
            }
            point = Some(joint.at);
            let own = self.joint_limits(joint);
            least = least.max(*own.start());
            most = most.min(*own.end());
        }
        match point {
            Some(_) => range_between(least, most),
            None => 0..=0,
        }
    }

    fn joint_limits(&self, joint: Joint) -> RangeInclusive<i64> {
        let layer_ref = &self.layers[joint.layer];
        let clip = |id: Option<ClipId>| id.and_then(|id| layer_ref.find(id));
        let (out, into) = (clip(joint.out), clip(joint.into));
        let mut least = -ENDLESS;
        let mut most = ENDLESS;
        if let Some(out) = out {
            least = least.max(1 - out.length);
            let media = out.media().map_or(0, |media| self.media_frames(media));
            most = most.min(out.tail_reach(media));
            if into.is_none()
                && let Some(next) = layer_ref.next_start(out.id)
            {
                most = most.min(next - out.end());
            }
        }
        if let Some(into) = into {
            most = most.min(into.length - 1);
            least = least.max(-into.head_reach());
            if out.is_none() {
                least = least.max(layer_ref.previous_end(into.id) - into.start);
            }
        }
        range_between(least, most)
    }

    #[must_use]
    pub fn slide_limits(&self, clips: &[ClipId]) -> RangeInclusive<i64> {
        let mut least = -ENDLESS;
        let mut most = ENDLESS;
        for id in clips {
            let own = self.slide_limit(*id);
            least = least.max(*own.start());
            most = most.min(*own.end());
        }
        match clips.is_empty() {
            true => 0..=0,
            false => range_between(least, most),
        }
    }

    fn slide_limit(&self, id: ClipId) -> RangeInclusive<i64> {
        let Some((layer, clip)) = self.locate(id) else {
            return 0..=0;
        };
        let layer_ref = &self.layers[layer];
        let (before, after) = self.abutting(id);
        let before = before.and_then(|before| layer_ref.find(before));
        let after = after.and_then(|after| layer_ref.find(after));
        let mut least = before.map_or(layer_ref.previous_end(id) - clip.start, |before| {
            1 - before.length
        });
        let mut most = match after {
            Some(after) => after.length - 1,
            None => layer_ref
                .next_start(id)
                .map_or(ENDLESS, |next| next - clip.end()),
        };
        if let Some(before) = before {
            let media = before.media().map_or(0, |media| self.media_frames(media));
            most = most.min(before.tail_reach(media));
        }
        if let Some(after) = after {
            least = least.max(-after.head_reach());
        }
        range_between(least.max(-clip.start), most)
    }

    fn abutting(&self, id: ClipId) -> (Option<ClipId>, Option<ClipId>) {
        let out = self.joint(EditPoint::head(id)).and_then(|joint| joint.out);
        let into = self.joint(EditPoint::tail(id)).and_then(|joint| joint.into);
        (out, into)
    }

    pub(crate) fn ripple_trim(&mut self, clips: &[ClipId], edge: Edge, by: i64) -> Result<Applied> {
        self.check_unlocked(clips)?;
        let Some(first) = clips.first() else {
            return Err(Error::UnknownClip);
        };
        if !self.ripple_limits(clips, edge).contains(&by) {
            return Err(Error::OutOfReach);
        }
        let (_, clip) = self.locate(*first).ok_or(Error::UnknownClip)?;
        let (point, shift) = match edge {
            Edge::Head => (clip.start, -by),
            Edge::Tail => (clip.end(), by),
        };
        self.ripple_from(point, shift, clips);
        for id in clips {
            self.held_mut(*id)?.stretching(|clip| match edge {
                Edge::Head => {
                    let start = clip.start;
                    clip.cut_head(by);
                    clip.start = start;
                }
                Edge::Tail => clip.cut_tail(-by),
            });
        }
        Ok(Applied::selecting(clips.to_vec()))
    }

    pub(crate) fn roll(&mut self, edit_points: &[EditPoint], by: i64) -> Result<Applied> {
        let joints: Vec<Joint> = edit_points
            .iter()
            .map(|edit_point| self.joint(*edit_point).ok_or(Error::UnknownClip))
            .collect::<Result<_>>()?;
        if joints.is_empty() {
            return Err(Error::NoEditPoint);
        }
        let sides: Vec<ClipId> = joints
            .iter()
            .flat_map(|joint| joint.out.into_iter().chain(joint.into))
            .collect();
        self.check_unlocked(&sides)?;
        if !self.roll_limits(edit_points).contains(&by) {
            return Err(Error::OutOfReach);
        }
        for joint in joints {
            if let Some(out) = joint.out {
                self.held_mut(out)?.stretching(|clip| clip.cut_tail(-by));
            }
            if let Some(into) = joint.into {
                self.held_mut(into)?.stretching(|clip| clip.cut_head(by));
            }
        }
        Ok(Applied::default())
    }

    pub(crate) fn slide(&mut self, clips: &[ClipId], by: i64) -> Result<Applied> {
        self.check_unlocked(clips)?;
        if !self.slide_limits(clips).contains(&by) {
            return Err(Error::OutOfReach);
        }
        for id in clips {
            self.slide_one(*id, by)?;
        }
        Ok(Applied::selecting(clips.to_vec()))
    }

    fn slide_one(&mut self, id: ClipId, by: i64) -> Result<()> {
        let (layer, _) = self.locate(id).ok_or(Error::UnknownClip)?;
        let (before, after) = self.abutting(id);
        let layer_ref = self.layer_mut(layer);
        if let Some(before) = before.and_then(|before| layer_ref.find_mut(before)) {
            before.stretching(|clip| clip.cut_tail(-by));
        }
        if let Some(after) = after.and_then(|after| layer_ref.find_mut(after)) {
            after.stretching(|clip| clip.cut_head(by));
        }
        if let Some(clip) = layer_ref.find_mut(id) {
            clip.start += by;
        }
        layer_ref.clips.sort_by_key(|clip| clip.start);
        Ok(())
    }

    pub(crate) fn extract(&mut self, span: &Range<i64>) -> Result<Applied> {
        if span.is_empty() || span.start < 0 {
            return Err(Error::NothingToTrim);
        }
        let carved: Vec<usize> = self
            .layers
            .iter()
            .enumerate()
            .filter(|(_, layer)| !layer.locked && !layer.is_empty_over(span))
            .map(|(index, _)| index)
            .collect();
        for layer in carved {
            self.carve(layer, span);
        }
        self.ripple_from(span.end, span.start - span.end, &[]);
        Ok(Applied::selecting(Vec::new()))
    }

    pub(crate) fn ripple_from(&mut self, frame: i64, by: i64, except: &[ClipId]) {
        for layer in self
            .layers
            .iter_mut()
            .filter(|layer| !layer.locked && layer.shifts_from(frame, except))
        {
            Arc::make_mut(layer).shift_from(frame, by, except);
        }
        self.markers.shift_from(frame, by);
    }
}

fn range_between(least: i64, most: i64) -> RangeInclusive<i64> {
    match least <= most {
        true => least..=most,
        false => 0..=0,
    }
}
