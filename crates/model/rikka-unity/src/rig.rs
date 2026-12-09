use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Model, NodeId, Phase, PoseState, Rig, Transform, dependency_order};

use crate::avatar::UnityAvatar;

const SHORTEST_TWIST: f32 = 1e-6;

#[derive(Clone, Copy, Debug)]
struct Rest {
    local: Quat,
    from_source: Quat,
}

#[derive(Clone, Debug)]
pub(crate) struct Constrained {
    order: Vec<(NodeId, Option<usize>)>,
    rests: Vec<Rest>,
}

impl Constrained {
    pub(crate) fn new(model: &Model, avatar: &UnityAvatar) -> Self {
        let worlds = model.world_transforms();
        let mut constrained = vec![None; model.nodes.len()];
        for (index, constraint) in avatar.constraints.iter().enumerate() {
            constrained[constraint.node.index()] = Some(index);
        }
        Self {
            order: dependency_order(model, |node| {
                constrained[node.index()].map(|index| avatar.constraints[index].source)
            })
            .into_iter()
            .map(|node| (node, constrained[node.index()]))
            .collect(),
            rests: avatar
                .constraints
                .iter()
                .map(|constraint| Rest {
                    local: model.node(constraint.node).transform.rotation,
                    from_source: (turn_of(worlds[constraint.source.index()]).inverse()
                        * turn_of(worlds[constraint.node.index()]))
                    .normalize(),
                })
                .collect(),
        }
    }
}

impl Rig for Constrained {
    fn evaluate(&mut self, model: &Model, _: Mat4, state: PoseState<'_>, phase: Phase) {
        if phase == Phase::AfterPhysics {
            return;
        }
        let PoseState {
            locals,
            parents,
            world,
            ..
        } = state;
        let constraints = model
            .extensions
            .get::<UnityAvatar>()
            .map(|avatar| avatar.constraints.as_slice())
            .unwrap_or_default();
        for (node, constrained) in &self.order {
            if let Some((constraint, rest)) =
                constrained.and_then(|index| constraints.get(index).zip(self.rests.get(index)))
            {
                let above = turn_of(parents.above(model, *node, world));
                let source = turn_of(world[constraint.source.index()]);
                let followed = rest.local.inverse() * above.inverse() * source * rest.from_source;
                let turned = match constraint.axis {
                    Some(axis) => twist(followed, axis),
                    None => followed.normalize(),
                };
                locals[node.index()].rotation =
                    (rest.local * Quat::IDENTITY.slerp(turned, constraint.weight)).normalize();
            }
            parents.place(model, *node, locals, world);
        }
    }

    fn duplicate(&self) -> Box<dyn Rig> {
        Box::new(self.clone())
    }
}

fn turn_of(world: Mat4) -> Quat {
    Transform::from_matrix(world).rotation
}

fn twist(rotation: Quat, axis: Vec3) -> Quat {
    let along = axis * rotation.xyz().dot(axis);
    let twist = Quat::from_xyzw(along.x, along.y, along.z, rotation.w);
    match twist.length() > SHORTEST_TWIST {
        true if twist.w < 0.0 => -twist.normalize(),
        true => twist.normalize(),
        false => Quat::IDENTITY,
    }
}
