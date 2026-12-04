use rikka_model_core::bake::{self, Subdivision};
use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Animation, Model, NodeId, Pose, Track, Transform};

use super::rest::Skeleton;
use crate::animation::AnimatedExpression;

const FRAME_STEP: f64 = 1.0 / 30.0;

const DISTANCE: f32 = 1e-4;

const ANGLE: f32 = 1e-4;

const WEIGHT: f32 = 1e-4;

#[derive(Clone, Debug)]
pub(super) struct Frame {
    pub rotations: Vec<Quat>,
    pub hips: Vec3,
    pub weights: Vec<f32>,
    pub gaze: Option<Quat>,
}

impl bake::Sample for Frame {
    fn strays(&self, start: &Self, end: &Self, factor: f32) -> bool {
        let turned = |actual: Quat, from: Quat, to: Quat| {
            2.0 * (from.slerp(to, factor).inverse() * actual).xyz().length() > ANGLE
        };
        let straight = start.hips.lerp(end.hips, factor);
        (straight - self.hips).length() > DISTANCE * (1.0 + self.hips.length())
            || self
                .rotations
                .iter()
                .zip(start.rotations.iter().zip(&end.rotations))
                .any(|(actual, (from, to))| turned(*actual, *from, *to))
            || self
                .weights
                .iter()
                .zip(start.weights.iter().zip(&end.weights))
                .any(|(actual, (from, to))| (from + (to - from) * factor - actual).abs() > WEIGHT)
            || match (self.gaze, start.gaze, end.gaze) {
                (Some(actual), Some(from), Some(to)) => turned(actual, from, to),
                _ => false,
            }
    }
}

pub(super) struct Sampler<'a> {
    model: &'a Model,
    animation: &'a Animation,
    skeleton: &'a Skeleton,
    expressions: &'a [AnimatedExpression],
    gaze: Option<NodeId>,
    order: Vec<NodeId>,
    pose: Pose,
    world: Vec<Mat4>,
    normalized: Vec<Quat>,
}

impl<'a> Sampler<'a> {
    pub(super) fn new(
        model: &'a Model,
        animation: &'a Animation,
        skeleton: &'a Skeleton,
        expressions: &'a [AnimatedExpression],
        gaze: Option<NodeId>,
    ) -> Self {
        Self {
            model,
            animation,
            skeleton,
            expressions,
            gaze,
            order: model.order(),
            pose: Pose::rest(model),
            world: vec![Mat4::IDENTITY; model.nodes.len()],
            normalized: Vec::with_capacity(skeleton.bones.len()),
        }
    }

    pub(super) fn bake(mut self) -> Vec<(f64, Frame)> {
        let seeds: Vec<f64> = self
            .animation
            .channels
            .iter()
            .flat_map(|channel| times(&channel.track))
            .map(|&time| f64::from(time))
            .collect();
        let baked = bake::adaptive(seeds, Subdivision::Grid { step: FRAME_STEP }, |time| {
            self.sample(time)
        });
        match baked.is_empty() {
            true => vec![(0.0, self.sample(0.0))],
            false => baked,
        }
    }

    fn sample(&mut self, time: f64) -> Frame {
        self.pose.reset(self.model);
        self.animation.apply(time as f32, &mut self.pose);
        for &node in &self.order {
            let parent = self.model.parent_world(node, &self.world);
            self.world[node.index()] = parent * self.pose.local(node).to_matrix();
        }

        let facing = self.skeleton.facing;
        self.normalized.clear();
        let mut rotations = Vec::with_capacity(self.skeleton.bones.len());
        let mut hips = Vec3::ZERO;
        for bone in &self.skeleton.bones {
            let placed = Transform::from_matrix(self.world[bone.node.index()]);
            let normalized = facing * placed.rotation * bone.rotation.inverse();
            rotations.push(match bone.parent {
                Some(parent) => self.normalized[parent].inverse() * normalized,
                None => {
                    hips = facing * placed.translation;
                    normalized
                }
            });
            self.normalized.push(normalized);
        }
        Frame {
            rotations,
            hips,
            weights: self
                .expressions
                .iter()
                .map(|expression| expression.weight(&self.pose))
                .collect(),
            gaze: self.gaze.map(|node| self.pose.local(node).rotation),
        }
    }
}

pub(super) fn times(track: &Track) -> &[f32] {
    match track {
        Track::Translation(curve) | Track::Scale(curve) => &curve.times,
        Track::Rotation(curve) => &curve.times,
        Track::Weights(weights) => &weights.times,
    }
}
