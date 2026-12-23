mod adopting;
mod bones;
mod clip;
mod contact;
mod reduce;
mod retarget;
mod seeds;
mod standard;
mod vmd;

use std::sync::Arc;

use animator_body::{Body, Faces, HumanPose, Limb, Worlds};
use animator_solve::ground;
use animator_track::Tracks;
use rikka_mmd::{VmdBoneFrame, VmdPropertyFrame};
use rikka_model_core::{Model, NodeId};
use rustc_hash::FxHashMap;

use crate::motion::HumanMotion;
use crate::part::{Goal, Part};
use crate::sample::{Pinned, PoseSample};
use crate::{FRAMES_PER_WORKER, PARALLEL};

use contact::standing;
use reduce::reduce;

pub(crate) use reduce::Precision;
pub(crate) use seeds::Seeds;

pub use clip::Clip;
pub use retarget::{Recipient, Retarget};
pub use standard::standard_figure;

#[derive(Clone, Copy, Debug)]
pub struct Target<'a> {
    pub model: &'a Arc<Model>,
    pub body: Option<&'a Body>,
    pub faces: &'a Faces,
}

impl<'a> Target<'a> {
    fn drives(&self, node: NodeId) -> bool {
        self.body.is_some_and(|body| body.mapping().is_driven(node))
    }

    fn driven(self) -> Driven<'a> {
        Driven {
            nodes: node_names(self.model),
            target: self,
        }
    }
}

struct Driven<'a> {
    nodes: FxHashMap<&'a str, NodeId>,
    target: Target<'a>,
}

impl Driven<'_> {
    fn names(&self, name: &str) -> bool {
        self.nodes
            .get(name)
            .is_some_and(|node| self.target.drives(*node))
    }
}

fn kept_bones<'a>(
    frames: impl IntoIterator<Item = &'a VmdBoneFrame>,
    keeps: impl Fn(&str) -> bool,
) -> Tracks<VmdBoneFrame> {
    frames
        .into_iter()
        .filter(|frame| keeps(&frame.bone))
        .cloned()
        .collect()
}

fn kept_switches<'a>(
    frames: impl IntoIterator<Item = &'a VmdPropertyFrame>,
    keeps: impl Fn(&str) -> bool,
) -> Tracks<VmdPropertyFrame> {
    frames
        .into_iter()
        .map(|frame| VmdPropertyFrame {
            ik: frame
                .ik
                .iter()
                .filter(|(name, _)| keeps(name))
                .cloned()
                .collect(),
            ..frame.clone()
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Source<'a> {
    model: &'a Arc<Model>,
    body: &'a Body,
}

pub(crate) struct Performer {
    pub(crate) model: Arc<Model>,
    pub(crate) body: Arc<Body>,
}

impl Performer {
    fn source(&self) -> Source<'_> {
        Source {
            model: &self.model,
            body: &self.body,
        }
    }
}

pub(crate) fn node_names(model: &Model) -> FxHashMap<&str, NodeId> {
    model
        .nodes
        .iter()
        .enumerate()
        .map(|(index, node)| (node.name.as_str(), NodeId(index as u32)))
        .collect()
}

struct Recording {
    poses: Vec<HumanPose>,
    keyed: Vec<(NodeId, u32)>,
}

fn human_motion(source: Source<'_>, target: &Body, recording: &Recording) -> Option<HumanMotion> {
    let seeds = Seeds::new(source.model, source.body, &recording.keyed);
    let poses: Vec<HumanPose> = PARALLEL
        .grain(FRAMES_PER_WORKER)
        .collect(recording.poses.len(), |frame| {
            adopted(target, &recording.poses[frame], source.body)
        });
    let acting = Acting {
        poses: &poses,
        parts: &Part::ALL,
        pinned: None,
        seeds: &seeds,
        precision: Precision::IMPORTED,
    };
    let human = acting.keyed(target);
    (!human.is_empty()).then_some(human)
}

fn adopted(target: &Body, pose: &HumanPose, source: &Body) -> HumanPose {
    let mut adopted = target.adopt(pose, source);
    if !std::ptr::eq(target, source) {
        ground(target, &mut adopted);
    }
    adopted
}

pub(crate) struct Acting<'a> {
    pub(crate) poses: &'a [HumanPose],
    pub(crate) parts: &'a [Part],
    pub(crate) pinned: Option<&'a [[bool; 2]]>,
    pub(crate) seeds: &'a Seeds,
    pub(crate) precision: Precision,
}

impl Acting<'_> {
    pub(crate) fn keyed(&self, body: &Body) -> HumanMotion {
        let poses = self.poses;
        let worlds: Vec<Worlds> = PARALLEL
            .grain(FRAMES_PER_WORKER)
            .collect(poses.len(), |frame| body.fk(&poses[frame]));
        let pins: [Vec<bool>; 4] = Limb::ALL.map(|limb| match (limb.is_leg(), self.pinned) {
            (true, _) => standing(body, &worlds, limb.side()),
            (false, Some(pinned)) => pinned
                .iter()
                .map(|pinned| pinned[limb.side() as usize])
                .collect(),
            (false, None) => vec![false; poses.len()],
        });
        let scale = body.scale();
        let pose_sample: Vec<PoseSample> =
            PARALLEL
                .grain(FRAMES_PER_WORKER)
                .collect(poses.len(), |frame| {
                    let mut pose_sample = PoseSample::resting(&poses[frame]);
                    for limb in Limb::ALL {
                        pose_sample.pins[limb.index()] = Pinned::new(
                            pins[limb.index()][frame],
                            Goal::from_worlds(&worlds[frame], limb, scale),
                        );
                    }
                    pose_sample
                });
        let reduced = PARALLEL.map(self.parts.iter().copied(), |part| {
            let values: Vec<_> = pose_sample
                .iter()
                .map(|sample| sample.values(part))
                .collect();
            let pinned: &[bool] = part
                .limb()
                .map_or(&[], |limb| pins[limb.index()].as_slice());
            reduce(
                part,
                &values,
                &switches(pinned),
                pinned,
                self.seeds.keyed_frames(part),
                self.precision,
            )
        });
        let mut human = HumanMotion::default();
        for key in reduced.into_iter().flatten() {
            human.insert(key);
        }
        human
    }
}

fn switches(pinned: &[bool]) -> Vec<u32> {
    pinned
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0] != pair[1])
        .flat_map(|(at, _)| [at as u32, at as u32 + 1])
        .collect()
}
