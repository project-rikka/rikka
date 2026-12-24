use std::ops::{Range, RangeInclusive};
use std::sync::Arc;

use crate::clip::{Clip, ClipId, Source};
use crate::edit::Applied;
use crate::error::{Error, Result};
use crate::project::{Edge, Project};
use crate::transitions::EditPoint;

const ENDLESS: i64 = Project::LONGEST;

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
}

impl Project {
    fn tail_reach(&self, clip: &Clip) -> i64 {
        match &clip.source {
            Source::Footage {
                media, source_in, ..
            } => {
                let unread = (self.media_frames(*media) - source_in) as f64;
                (unread / clip.speed()).floor() as i64 - clip.length
            }
            Source::Graphic(_) | Source::Region(_) | Source::Camera(_) => ENDLESS,
        }
    }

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
    pub fn trim_limits(&self, clips: &[ClipId], edge: Edge) -> RangeInclusive<i64> {
        let mut least = -ENDLESS;
        let mut most = ENDLESS;
        let mut any = false;
        for (index, clip) in clips.iter().filter_map(|id| self.locate(*id)) {
            any = true;
            let layer = &self.layers[index];
            match edge {
                Edge::Head => {
                    least = least
                        .max(-clip.head_reach())
                        .max(layer.previous_end(clip.id) - clip.start);
                    most = most.min(clip.length - 1);
                }
                Edge::Tail => {
                    least = least.max(1 - clip.length);
                    most = most.min(self.tail_reach(clip));
                    if let Some(next) = layer.next_start(clip.id) {
                        most = most.min(next - clip.end());
                    }
                }
            }
        }
        match any {
            true => range_between(least, most),
            false => 0..=0,
        }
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
            let (own_least, own_most, at) = match edge {
                Edge::Head => (-clip.head_reach(), clip.length - 1, clip.start),
                Edge::Tail => (1 - clip.length, self.tail_reach(clip), clip.end()),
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
            most = most.min(self.tail_reach(out));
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
            let own = self.slide_limit(*id, clips);
            least = least.max(*own.start());
            most = most.min(*own.end());
        }
        match clips.is_empty() {
            true => 0..=0,
            false => range_between(least, most),
        }
    }

    fn slide_limit(&self, id: ClipId, sliding: &[ClipId]) -> RangeInclusive<i64> {
        let Some((layer, clip)) = self.locate(id) else {
            return 0..=0;
        };
        let (before, after) = self.standing_beside(layer, id, sliding);
        let mut least = -clip.start;
        let mut most = ENDLESS;
        match before {
            Some(before) if before.end() == clip.start => {
                least = least.max(1 - before.length);
                most = most.min(self.tail_reach(before));
            }
            Some(before) => least = least.max(before.end() - clip.start),
            None => {}
        }
        match after {
            Some(after) if after.start == clip.end() => {
                least = least.max(-after.head_reach());
                most = most.min(after.length - 1);
            }
            Some(after) => most = most.min(after.start - clip.end()),
            None => {}
        }
        range_between(least, most)
    }

    fn standing_beside(
        &self,
        layer: usize,
        id: ClipId,
        sliding: &[ClipId],
    ) -> (Option<&Clip>, Option<&Clip>) {
        let clips = &self.layers[layer].clips;
        let Some(index) = clips.iter().position(|clip| clip.id == id) else {
            return (None, None);
        };
        let standing = |at: Option<usize>| {
            at.and_then(|at| clips.get(at))
                .map(Arc::as_ref)
                .filter(|clip| !sliding.contains(&clip.id))
        };
        (standing(index.checked_sub(1)), standing(Some(index + 1)))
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
        let mut joints: Vec<Joint> = Vec::with_capacity(edit_points.len());
        for edit_point in edit_points {
            let joint = self.joint(*edit_point).ok_or(Error::UnknownClip)?;
            if !joints.contains(&joint) {
                joints.push(joint);
            }
        }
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
        let mut stretches = Vec::with_capacity(clips.len() * 2);
        for id in clips {
            let (layer, clip) = self.locate(*id).ok_or(Error::UnknownClip)?;
            let (before, after) = self.standing_beside(layer, *id, clips);
            if let Some(before) = before.filter(|before| before.end() == clip.start) {
                stretches.push((before.id, Edge::Tail));
            }
            if let Some(after) = after.filter(|after| after.start == clip.end()) {
                stretches.push((after.id, Edge::Head));
            }
        }
        for (id, edge) in stretches {
            self.held_mut(id)?.stretching(|clip| match edge {
                Edge::Head => clip.cut_head(by),
                Edge::Tail => clip.cut_tail(-by),
            });
        }
        for id in clips {
            self.held_mut(*id)?.start += by;
        }
        Ok(Applied::selecting(clips.to_vec()))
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
