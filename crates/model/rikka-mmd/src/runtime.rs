use rikka_model_core::glam::{EulerRot, Mat3, Mat4, Quat, Vec3};

use rikka_model_core::{
    MaterialId, Model, NodeId, ParentWorlds, Phase, PoseState, Rig, Tints, Transform,
};

use super::pmx::surface::{Retouch, paint};
use super::pmx::{Pmx, PmxBoneFlags, PmxIk, PmxOffsets};

#[expect(
    clippy::approx_constant,
    reason = "MMD 9.32 bounds IK steps by 3.14, not π"
)]
const HALF_TURN: f32 = 3.14;

const STEP_SCALE: f32 = 0.25;
const STEP_BOUND: f32 = 2.0;
const GIMBAL_BOUND: f32 = 1.535_889;

const REACHED: f32 = 1e-7;
const SHORTEST: f32 = 1.192_092_9e-7;

const MAX_PASSES: f32 = 360.0;
const MAX_LOOPS: u32 = 1024;

const UNMOVED: u32 = u32::MAX;

#[derive(Clone, Debug)]
pub struct Puppet {
    order: Vec<usize>,
    reaching: Vec<usize>,
    after: usize,
    reaching_after: usize,
    ik: Vec<Quat>,
    resting: Vec<bool>,
    weights: Vec<f32>,
    moved: Vec<(usize, Transform)>,
    moved_slots: Vec<u32>,
    chains: Vec<IkChain>,
    tints: Tints,
    retouches: Vec<MorphShare>,
    painted: Vec<MorphShare>,
    rest: Vec<Vec3>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct MorphShare {
    morph: usize,
    weight: f32,
}

#[derive(Clone, Debug, Default)]
struct IkChain {
    nodes: Vec<NodeId>,
    link_starts: Vec<usize>,
}

impl IkChain {
    fn new(model: &Model, pmx: &Pmx, ik: Option<&PmxIk>) -> Self {
        let Some(ik) = ik.filter(|ik| ik.target < pmx.bones.len()) else {
            return Self::default();
        };
        let mut nodes = Vec::new();
        let mut gather = |node: NodeId| {
            let first = nodes.len();
            let mut cursor = Some(node);
            while let Some(node) = cursor.filter(|node| !nodes.contains(node)) {
                nodes.push(node);
                cursor = model.node(node).parent;
            }
            nodes[first..].reverse();
        };
        gather(pmx.bones[ik.target].node);
        for link in &ik.links {
            if let Some(bone) = pmx.bones.get(link.bone) {
                gather(bone.node);
            }
        }
        let link_starts = ik
            .links
            .iter()
            .map(|link| {
                pmx.bones
                    .get(link.bone)
                    .and_then(|bone| nodes.iter().position(|node| *node == bone.node))
                    .unwrap_or(nodes.len())
            })
            .collect();
        Self { nodes, link_starts }
    }
}

impl Puppet {
    #[must_use]
    pub fn new(model: &Model) -> Option<Self> {
        let pmx = model.extensions.get::<Pmx>()?;
        if pmx
            .bones
            .iter()
            .any(|bone| bone.node.index() >= model.nodes.len())
        {
            return None;
        }
        let late = |bone: usize| pmx.bones[bone].flags.has(PmxBoneFlags::PHYSICS_AFTER);
        let mut order: Vec<usize> = (0..pmx.bones.len()).collect();
        order.sort_by_key(|bone| (late(*bone), pmx.bones[*bone].layer, *bone));
        let reaching: Vec<usize> = order
            .iter()
            .copied()
            .filter(|bone| pmx.bones[*bone].ik.is_some())
            .collect();
        let chains = reaching
            .iter()
            .map(|bone| IkChain::new(model, pmx, pmx.bones[*bone].ik.as_ref()))
            .collect();
        Some(Self {
            after: order.iter().take_while(|bone| !late(**bone)).count(),
            reaching_after: reaching.iter().take_while(|bone| !late(**bone)).count(),
            order,
            reaching,
            ik: vec![Quat::IDENTITY; pmx.bones.len()],
            resting: vec![false; pmx.bones.len()],
            weights: vec![0.0; pmx.morphs.len()],
            moved: Vec::new(),
            moved_slots: vec![UNMOVED; pmx.bones.len()],
            chains,
            tints: bound_materials(model, pmx),
            retouches: Vec::new(),
            painted: Vec::new(),
            rest: model
                .nodes
                .iter()
                .map(|node| node.transform.translation)
                .collect(),
        })
    }

    #[must_use]
    pub fn is_reaching(&self, bone: usize) -> bool {
        self.resting.get(bone).is_some_and(|resting| !resting)
    }

    pub fn set_reaching(&mut self, bone: usize, reaching: bool) {
        if let Some(resting) = self.resting.get_mut(bone) {
            *resting = !reaching;
        }
    }

    pub fn reach_everywhere(&mut self) {
        self.resting.fill(false);
    }
}

impl Rig for Puppet {
    fn evaluate(&mut self, model: &Model, _transform: Mat4, state: PoseState<'_>, phase: Phase) {
        let Some(pmx) = model.extensions.get::<Pmx>() else {
            return;
        };
        evaluate(model, pmx, self, state, phase);
    }

    fn duplicate(&self) -> Box<dyn Rig> {
        Box::new(self.clone())
    }

    fn tints(&self) -> Option<&Tints> {
        Some(&self.tints)
    }
}

fn bound_materials(model: &Model, pmx: &Pmx) -> Tints {
    let every = 0..model.materials.len() as u32;
    let bound = pmx
        .morphs
        .iter()
        .filter_map(|morph| match &morph.offsets {
            PmxOffsets::Material(offsets) => Some(offsets),
            _ => None,
        })
        .flatten()
        .flat_map(|offset| match offset.material {
            Some(material) => material as u32..material as u32 + 1,
            None => every.clone(),
        })
        .map(MaterialId);
    Tints::for_materials(model, bound)
}

fn evaluate(model: &Model, pmx: &Pmx, rig: &mut Puppet, state: PoseState<'_>, phase: Phase) {
    let PoseState {
        order,
        locals,
        parents,
        world,
        weights,
    } = state;

    let (bones, iks) = match phase {
        Phase::BeforePhysics => {
            resolve_weights(pmx, rig, weights);
            bone_offsets(pmx, rig);
            apply_material_morphs(model, pmx, rig);
            for (bone, offset) in &rig.moved {
                if let Some(local) = locals.get_mut(pmx.bones[*bone].node.index()) {
                    local.translation += offset.translation;
                    local.rotation = (local.rotation * offset.rotation).normalize();
                }
            }
            parents.place_all(model, order, locals, world);
            (0..rig.after, 0..rig.reaching_after)
        }
        Phase::AfterPhysics if rig.after == rig.order.len() => return,
        Phase::AfterPhysics => (
            rig.after..rig.order.len(),
            rig.reaching_after..rig.reaching.len(),
        ),
    };

    let mut reaching = iks.start;
    for index in bones.clone() {
        let bone = rig.order[index];
        let layer = pmx.bones[bone].layer;
        append(pmx, bone, locals, &rig.rest);
        parents.place(model, pmx.bones[bone].node, locals, world);

        let last = index + 1 == bones.end || pmx.bones[rig.order[index + 1]].layer != layer;
        while last && reaching < iks.end {
            let ik_bone = rig.reaching[reaching];
            if pmx.bones[ik_bone].layer > layer {
                break;
            }
            if !rig.resting[ik_bone] {
                reach(model, pmx, rig, reaching, parents, locals, world);
            }
            reaching += 1;
        }
    }
    parents.place_all(model, order, locals, world);
}

fn resolve_weights(pmx: &Pmx, rig: &mut Puppet, weights: &mut [Vec<f32>]) {
    let Some(root_weights) = weights.get_mut(pmx.root.index()) else {
        return;
    };
    root_weights.resize(pmx.morphs.len(), 0.0);
    rig.weights.clear();
    rig.weights.extend_from_slice(root_weights);
    let retouches = |morph: usize| matches!(pmx.morphs[morph].offsets, PmxOffsets::Material(_));
    rig.retouches.clear();
    rig.retouches.extend(
        rig.weights
            .iter()
            .enumerate()
            .filter(|(morph, weight)| **weight != 0.0 && retouches(*morph))
            .map(|(morph, &weight)| MorphShare { morph, weight }),
    );

    for round in 0..8 {
        let mut moved = false;
        for (index, morph) in pmx.morphs.iter().enumerate() {
            let PmxOffsets::Group(offsets) = &morph.offsets else {
                continue;
            };
            let weight = rig.weights[index];
            if weight == 0.0 {
                continue;
            }
            for offset in offsets {
                if offset.morph == index || offset.morph >= rig.weights.len() {
                    continue;
                }
                let share = weight * offset.ratio;
                rig.weights[offset.morph] += share;
                if share != 0.0 && retouches(offset.morph) {
                    rig.retouches.push(MorphShare {
                        morph: offset.morph,
                        weight: share,
                    });
                }
                moved = true;
            }
            rig.weights[index] = 0.0;
        }
        if !moved || round == 7 {
            break;
        }
    }

    for (slot, weight) in root_weights.iter_mut().zip(&rig.weights) {
        *slot = *weight;
    }
}

fn bone_offsets(pmx: &Pmx, rig: &mut Puppet) {
    for (bone, _) in rig.moved.drain(..) {
        rig.moved_slots[bone] = UNMOVED;
    }
    for (index, morph) in pmx.morphs.iter().enumerate() {
        let PmxOffsets::Bone(offsets) = &morph.offsets else {
            continue;
        };
        let weight = rig.weights.get(index).copied().unwrap_or(0.0);
        if weight == 0.0 {
            continue;
        }
        for offset in offsets {
            if offset.bone >= pmx.bones.len() {
                continue;
            }
            let turn = Quat::IDENTITY.slerp(offset.rotation, weight);
            match rig.moved_slots[offset.bone] {
                UNMOVED => {
                    rig.moved_slots[offset.bone] = rig.moved.len() as u32;
                    rig.moved.push((
                        offset.bone,
                        Transform {
                            translation: offset.translation * weight,
                            rotation: turn,
                            scale: Vec3::ONE,
                        },
                    ));
                }
                slot => {
                    let (_, offset_transform) = &mut rig.moved[slot as usize];
                    offset_transform.translation += offset.translation * weight;
                    offset_transform.rotation = (offset_transform.rotation * turn).normalize();
                }
            }
        }
    }
}

fn apply_material_morphs(model: &Model, pmx: &Pmx, rig: &mut Puppet) {
    if rig.painted == rig.retouches {
        return;
    }
    rig.painted.clone_from(&rig.retouches);
    let shares = &rig.retouches;
    rig.tints.repaint(model, |id, material| {
        let Some(pmx_material) = pmx.materials.get(id.index()) else {
            return;
        };
        let mut retouch = Retouch::default();
        for share in shares {
            let PmxOffsets::Material(offsets) = &pmx.morphs[share.morph].offsets else {
                continue;
            };
            for offset in offsets
                .iter()
                .filter(|offset| offset.material.is_none_or(|named| named == id.index()))
            {
                retouch.blend(offset, share.weight);
            }
        }
        paint(pmx_material, &retouch, material);
    });
}

fn append(pmx: &Pmx, bone: usize, locals: &mut [Transform], rest: &[Vec3]) {
    let pmx_bone = &pmx.bones[bone];
    let Some(append) = pmx_bone
        .append
        .filter(|append| append.parent < pmx.bones.len())
    else {
        return;
    };
    let node = pmx_bone.node.index();
    let above = pmx.bones[append.parent].node.index();

    if pmx_bone.flags.has(PmxBoneFlags::APPEND_ROTATE) {
        let taken = shared(locals[above].rotation, append.ratio);
        locals[node].rotation = (locals[node].rotation * taken).normalize();
    }
    if pmx_bone.flags.has(PmxBoneFlags::APPEND_TRANSLATE) {
        let moved = locals[above].translation - rest[above];
        locals[node].translation += moved * append.ratio;
    }
}

fn shared(rotation: Quat, ratio: f32) -> Quat {
    let unit = rotation.normalize();
    let mut angle = unit.w.clamp(-1.0, 1.0).acos();
    if unit.w < 0.0 {
        angle -= HALF_TURN;
    }
    let axis = Vec3::new(unit.x, unit.y, unit.z);
    let length = axis.length();
    if angle == 0.0 || length < SHORTEST {
        return Quat::IDENTITY;
    }
    let angle = angle * ratio;
    let scale = angle.sin() / length;
    Quat::from_xyzw(axis.x * scale, axis.y * scale, axis.z * scale, angle.cos())
}

fn reach(
    model: &Model,
    pmx: &Pmx,
    rig: &mut Puppet,
    reaching: usize,
    parents: ParentWorlds<'_>,
    locals: &mut [Transform],
    world: &mut [Mat4],
) {
    let pmx_bone = &pmx.bones[rig.reaching[reaching]];
    let Some(ik) = &pmx_bone.ik else {
        return;
    };
    if ik.target >= pmx.bones.len() || ik.links.is_empty() {
        return;
    }
    let target = pmx.bones[ik.target].node;
    let goal = world[pmx_bone.node.index()].w_axis.truncate();
    let step = ik.limit_angle * STEP_SCALE;
    let passes = passes(ik, step);

    let Puppet {
        ik: turns, chains, ..
    } = rig;
    let chain = &chains[reaching];
    let mut settled = false;
    for link in &ik.links {
        if let Some(turn) = turns.get_mut(link.bone) {
            *turn = Quat::IDENTITY;
        }
    }

    for pass in 0..passes {
        let hard = pass * 2 >= passes;
        let mut reached = false;
        for (depth, link) in ik.links.iter().enumerate() {
            if link.bone >= pmx.bones.len() {
                continue;
            }
            let node = pmx.bones[link.bone].node;
            let effector = world[target.index()].w_axis.truncate();
            let standing = world[node.index()].w_axis.truncate();
            let to_effector = (standing - effector).normalize_or_zero();
            let to_goal = (standing - goal).normalize_or_zero();
            if (to_effector - to_goal).length_squared() < REACHED {
                reached = true;
                break;
            }

            let parent = Mat3::from_mat4(parents.above(model, node, world));
            let axis = to_effector.cross(to_goal);
            let mut turned = (parent.transpose() * axis).normalize_or_zero();
            let mut factor = 1.0;
            if let Some(fixed) = pmx.bones[link.bone].fixed_axis {
                factor = turned.dot(fixed).signum();
                turned = fixed;
            } else if let Some(limits) = link.limits.filter(|_| !hard) {
                turned = restricted(turned, limits.lower, limits.upper).unwrap_or(turned);
            }
            if turned.length_squared() < SHORTEST {
                continue;
            }

            let angle = to_effector.dot(to_goal).clamp(-1.0, 1.0).acos() * 0.5 * factor;
            let bound = ((depth + 1) as f32 * step * STEP_BOUND).abs();
            let angle = angle.clamp(-bound, bound);
            let (sine, cosine) = angle.sin_cos();
            let turn = Quat::from_xyzw(turned.x * sine, turned.y * sine, turned.z * sine, cosine);

            let mut rotation = turn * turns[link.bone];
            if pass == 0 {
                rotation *= locals[node.index()].rotation;
            }
            if let Some(limits) = link.limits {
                rotation = limited(rotation, limits.lower, limits.upper, hard);
            }
            turns[link.bone] = rotation.normalize();
            locals[node.index()].rotation = turns[link.bone];

            let from = match settled {
                true => chain.link_starts[depth],
                false => 0,
            };
            for node in &chain.nodes[from..] {
                parents.place(model, *node, locals, world);
            }
            settled = true;
        }
        if reached {
            break;
        }
    }
}

fn passes(ik: &PmxIk, step: f32) -> usize {
    let mut passes = ik.loops.min(MAX_LOOPS) as f32;
    if step != 0.0 {
        passes = passes.max((std::f32::consts::PI / step).min(MAX_PASSES));
    }
    passes.max(1.0) as usize
}

fn restricted(axis: Vec3, lower: Vec3, upper: Vec3) -> Option<Vec3> {
    let locked = |component: usize| lower[component] == 0.0 && upper[component] == 0.0;
    let free = match (locked(0), locked(1), locked(2)) {
        (false, true, true) => Vec3::X,
        (true, false, true) => Vec3::Y,
        (true, true, false) => Vec3::Z,
        _ => return None,
    };
    Some(free * axis.dot(free).signum())
}

fn limited(rotation: Quat, lower: Vec3, upper: Vec3, hard: bool) -> Quat {
    let narrow = |axis: usize| {
        lower[axis] > -std::f32::consts::FRAC_PI_2 && upper[axis] < std::f32::consts::FRAC_PI_2
    };
    let (order, angles, pivot) = if narrow(0) {
        let (y, x, z) = rotation.to_euler(EulerRot::YXZ);
        (EulerRot::YXZ, Vec3::new(x, y, z), 0)
    } else if narrow(1) {
        let (z, y, x) = rotation.to_euler(EulerRot::ZYX);
        (EulerRot::ZYX, Vec3::new(x, y, z), 1)
    } else {
        let (x, z, y) = rotation.to_euler(EulerRot::XZY);
        (EulerRot::XZY, Vec3::new(x, y, z), 2)
    };

    let mut clamped = angles;
    clamped[pivot] = clamped[pivot].clamp(-GIMBAL_BOUND, GIMBAL_BOUND);
    for axis in 0..3 {
        clamped[axis] = inside(clamped[axis], lower[axis], upper[axis], hard);
    }
    match order {
        EulerRot::YXZ => Quat::from_euler(order, clamped.y, clamped.x, clamped.z),
        EulerRot::ZYX => Quat::from_euler(order, clamped.z, clamped.y, clamped.x),
        _ => Quat::from_euler(EulerRot::XZY, clamped.x, clamped.z, clamped.y),
    }
    .normalize()
}

fn inside(angle: f32, lower: f32, upper: f32, hard: bool) -> f32 {
    let mut folded = angle;
    if folded < lower {
        let reflected = lower * 2.0 - folded;
        folded = match reflected > upper || hard {
            true => lower,
            false => reflected,
        };
    }
    if upper < folded {
        let reflected = upper * 2.0 - folded;
        folded = match reflected < lower || hard {
            true => upper,
            false => reflected,
        };
    }
    folded
}
