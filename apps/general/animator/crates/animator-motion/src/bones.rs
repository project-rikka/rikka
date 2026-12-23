use std::sync::Arc;

use animator_body::Body;
use rikka_mmd::{Pmx, Puppet};
use rikka_model_core::glam::Mat4;
use rikka_model_core::{Instance, Model, NodeId, Transform};
use rustc_hash::FxHashSet;

use crate::detail_playback::DetailPlayback;
use crate::motion_bake::MotionBake;
use crate::sampled::{bone_keys, offset};
use crate::take::Take;
use crate::tuning::FRAMES_PER_SECOND;
use crate::{FRAMES_PER_WORKER, PARALLEL};

struct Reach {
    node: NodeId,
    parent: Option<NodeId>,
    target: NodeId,
}

impl Take {
    #[must_use]
    pub fn to_bones(&self, model: &Arc<Model>, body: &Body, bake: &MotionBake) -> Take {
        if self.human.is_none() {
            return self.clone();
        }
        bake.wait();
        let detail = DetailPlayback::new(
            model,
            Arc::new(Take {
                human: None,
                ..self.clone()
            }),
        );
        let mut posed: Vec<NodeId> = body.driven_nodes().to_vec();
        posed.extend(body.lobes().iter().map(|lobe| lobe.node));
        posed.sort_unstable();
        posed.dedup();
        let reaches = reaches(model, body);
        let keyed = self.last_frame() as usize + 1;
        let frames = keyed.max(bake.frames() as usize);
        let mut rows: Vec<Vec<Transform>> =
            PARALLEL
                .grain(FRAMES_PER_WORKER)
                .concat_chunks(frames, |range| {
                    let mut instance = Instance::new(Arc::clone(model));
                    range
                        .map(|frame| {
                            let time = frame as f32 / FRAMES_PER_SECOND;
                            detail.pose(time, &mut instance);
                            if let Some(puppet) = instance.rig_as_mut::<Puppet>() {
                                body.release(puppet);
                            }
                            bake.write(time, instance.pose_mut());
                            instance.refresh();
                            let mut row: Vec<Transform> = posed
                                .iter()
                                .map(|node| instance.pose().local(*node))
                                .collect();
                            row.extend(reached(&instance, &reaches));
                            row
                        })
                        .collect()
                });
        while rows.len() > keyed && rows[rows.len() - 1] == rows[rows.len() - 2] {
            rows.pop();
        }
        let columns = posed.iter().chain(reaches.iter().map(|reach| &reach.node));
        let mut replaced = FxHashSet::default();
        let mut keys = Vec::new();
        for (column, node) in columns.enumerate() {
            let name = &model.node(*node).name;
            replaced.insert(name.as_str());
            let rest = model.node(*node).transform;
            let offsets: Vec<Transform> =
                rows.iter().map(|row| offset(rest, row[column])).collect();
            keys.extend(bone_keys(name, &offsets));
        }
        Take {
            human: None,
            bones: self
                .bones
                .all_keys()
                .filter(|key| !replaced.contains(key.bone.as_str()))
                .cloned()
                .chain(keys)
                .collect(),
            ..self.clone()
        }
    }
}

fn reaches(model: &Model, body: &Body) -> Vec<Reach> {
    let Some(pmx) = model.extensions.get::<Pmx>() else {
        return Vec::new();
    };
    let mut reaches: Vec<Reach> = body
        .mapping()
        .reaching()
        .iter()
        .filter_map(|index| {
            let bone = pmx.bones.get(*index)?;
            let target = pmx.bones.get(bone.ik.as_ref()?.target)?;
            Some(Reach {
                node: bone.node,
                parent: model.node(bone.node).parent,
                target: target.node,
            })
        })
        .collect();
    reaches.sort_by_key(|reach| depth(model, reach.node));
    reaches
}

fn depth(model: &Model, node: NodeId) -> usize {
    std::iter::successors(model.node(node).parent, |parent| model.node(*parent).parent).count()
}

fn reached(instance: &Instance, reaches: &[Reach]) -> Vec<Transform> {
    let mut placed: Vec<(NodeId, Mat4)> = Vec::with_capacity(reaches.len());
    reaches
        .iter()
        .map(|reach| {
            let parent = reach.parent.map_or(Mat4::IDENTITY, |parent| {
                placed
                    .iter()
                    .find(|(node, _)| *node == parent)
                    .map_or_else(|| instance.world(parent), |(_, world)| *world)
            });
            let goal = instance.world(reach.target).w_axis.truncate();
            let mut local = instance.pose().local(reach.node);
            local.translation = parent.inverse().transform_point3(goal);
            placed.push((reach.node, parent * local.to_matrix()));
            local
        })
        .collect()
}
