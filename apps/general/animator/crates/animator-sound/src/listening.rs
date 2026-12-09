use std::collections::VecDeque;

use rikka_model_core::glam::{Mat4, Quat, Vec3};

use crate::arrangement::Arrangement;
use crate::levels::SoundLevels;
use crate::placement::{Placement, Source};
use crate::track::SoundTrack;

const HISTORY: usize = 8;

pub trait Listening {
    fn listener(&self, time: f64) -> Mat4;

    fn anchor(&self, source: &Source, time: f64) -> Option<Mat4>;
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Poses {
    pub time: f64,
    listener: Mat4,
    anchors: Vec<(Source, Mat4)>,
}

impl Poses {
    #[must_use]
    pub fn new(time: f64, view: Mat4) -> Self {
        Self {
            time,
            listener: rigid(view),
            anchors: Vec::new(),
        }
    }

    pub fn place(&mut self, source: Source, world: Mat4) {
        let world = rigid(world);
        match self.anchors.iter_mut().find(|(held, _)| *held == source) {
            Some((_, slot)) => *slot = world,
            None => self.anchors.push((source, world)),
        }
    }

    #[must_use]
    pub fn with_anchor(mut self, source: Source, world: Mat4) -> Self {
        self.place(source, world);
        self
    }

    #[must_use]
    pub fn view(&self) -> Mat4 {
        self.listener
    }

    #[must_use]
    pub fn anchor_world(&self, source: &Source) -> Option<Mat4> {
        self.anchors
            .iter()
            .find(|(held, _)| held == source)
            .map(|(_, world)| *world)
    }
}

impl Listening for Poses {
    fn listener(&self, _time: f64) -> Mat4 {
        self.listener
    }

    fn anchor(&self, source: &Source, _time: f64) -> Option<Mat4> {
        self.anchor_world(source)
    }
}

#[derive(Clone, Debug, Default)]
pub struct PoseTrack {
    poses: VecDeque<Poses>,
}

impl PoseTrack {
    #[must_use]
    pub fn new() -> Self {
        Self {
            poses: VecDeque::with_capacity(HISTORY),
        }
    }

    pub fn push(&mut self, poses: Poses) -> Option<Poses> {
        if self.poses.back().is_some_and(|last| poses.time < last.time) {
            self.poses.clear();
        }
        let evicted = (self.poses.len() == HISTORY)
            .then(|| self.poses.pop_front())
            .flatten();
        self.poses.push_back(poses);
        evicted
    }

    pub fn clear(&mut self) {
        self.poses.clear();
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.poses.is_empty()
    }

    fn bracket(&self, time: f64) -> Option<(&Poses, &Poses, f32)> {
        let after = self.poses.partition_point(|poses| poses.time <= time);
        let later = self.poses.get(after);
        let earlier = after.checked_sub(1).and_then(|at| self.poses.get(at));
        match (earlier, later) {
            (Some(earlier), Some(later)) => {
                let span = later.time - earlier.time;
                let progress = match span > 0.0 {
                    true => ((time - earlier.time) / span) as f32,
                    false => 1.0,
                };
                Some((earlier, later, progress))
            }
            (Some(only), None) | (None, Some(only)) => Some((only, only, 0.0)),
            (None, None) => None,
        }
    }
}

impl Listening for PoseTrack {
    fn listener(&self, time: f64) -> Mat4 {
        self.bracket(time)
            .map_or(Mat4::IDENTITY, |(earlier, later, progress)| {
                blend(
                    earlier.listener.inverse(),
                    later.listener.inverse(),
                    progress,
                )
                .inverse()
            })
    }

    fn anchor(&self, source: &Source, time: f64) -> Option<Mat4> {
        let (earlier, later, progress) = self.bracket(time)?;
        match (earlier.anchor_world(source), later.anchor_world(source)) {
            (Some(from), Some(to)) => Some(blend(from, to, progress)),
            (Some(only), None) | (None, Some(only)) => Some(only),
            (None, None) => None,
        }
    }
}

impl SoundTrack {
    #[must_use]
    pub fn heard_position(
        &self,
        levels: &SoundLevels,
        listening: &dyn Listening,
        time: f64,
    ) -> Option<Vec3> {
        let Placement::Spatial(spatial) = &self.placement else {
            return None;
        };
        let offset = levels.position();
        let world = match spatial.source.is_attached() {
            true => listening
                .anchor(&spatial.source, time)
                .map_or(offset, |holder| holder.transform_point3(offset)),
            false => offset,
        };
        Some(listening.listener(time).transform_point3(world))
    }
}

impl Arrangement {
    #[must_use]
    pub fn anchors(&self) -> Vec<Source> {
        let mut anchors: Vec<Source> = Vec::new();
        for source in self
            .tracks()
            .iter()
            .filter_map(|track| track.placement().source())
            .filter(|source| source.is_attached())
        {
            if !anchors.contains(source) {
                anchors.push(source.clone());
            }
        }
        anchors
    }

    #[must_use]
    pub fn is_spatial(&self) -> bool {
        self.tracks()
            .iter()
            .any(|track| track.placement().is_spatial())
    }
}

fn rigid(transform: Mat4) -> Mat4 {
    let (_, rotation, translation) = transform.to_scale_rotation_translation();
    Mat4::from_rotation_translation(rotation.normalize(), translation)
}

fn blend(from: Mat4, to: Mat4, progress: f32) -> Mat4 {
    if progress <= 0.0 {
        return from;
    }
    if progress >= 1.0 {
        return to;
    }
    let (_, from_rotation, from_translation) = from.to_scale_rotation_translation();
    let (_, to_rotation, to_translation) = to.to_scale_rotation_translation();
    let rotation: Quat = from_rotation.slerp(to_rotation, progress);
    Mat4::from_rotation_translation(rotation, from_translation.lerp(to_translation, progress))
}
