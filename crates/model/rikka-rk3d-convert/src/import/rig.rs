use std::collections::BTreeSet;

use glam::{Mat4, Quat, Vec3};
use rikka_humanoid::Anatomy;
use rikka_mmd::Pmx;
use rikka_model_core::{HumanBone, Model, NodeId, SkinId, Transform};
use rikka_rk3d::{
    Bone, BoneTransform, ElementRef, Key, KeyMaker, Names, Owner, PartRef, Pose, Scope,
};
use rikka_unity::UnityAvatar;
use rikka_vrm::Vrm;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::export::ENGLISH;

const SAME: f32 = 1e-4;
const VISIBLE_ERROR: f32 = 1e-3;

pub(super) struct Bones {
    pub(super) nodes: Vec<NodeId>,
    index: FxHashMap<NodeId, usize>,
    keys: Vec<Key>,
    parents: Vec<Option<usize>>,
    rest: Vec<Mat4>,
    residue: Vec<Mat4>,
    above: Vec<Mat4>,
    current: Vec<Mat4>,
    skins: Vec<Vec<Mat4>>,
    human: Vec<Option<HumanBone>>,
    pub(super) owners: Vec<Option<PartRef>>,
    pub(super) warnings: Vec<String>,
}

fn rigid(matrix: Mat4) -> Mat4 {
    let placed = Transform::from_matrix(matrix);
    Mat4::from_rotation_translation(placed.rotation, placed.translation)
}

fn is_same(one: Mat4, other: Mat4) -> bool {
    let size = one
        .to_cols_array()
        .iter()
        .fold(1.0f32, |size, value| size.max(value.abs()));
    one.abs_diff_eq(other, SAME * size)
}

fn needed(model: &Model, anatomy: &Anatomy) -> FxHashSet<NodeId> {
    let mut needed: FxHashSet<NodeId> = model
        .skins
        .iter()
        .flat_map(|skin| skin.joints.iter().copied())
        .collect();
    needed.extend(anatomy.humanoid().bones().map(|(_, node)| node));
    if let Some(vrm) = model.extensions.get::<Vrm>() {
        let springs = &vrm.spring_bone;
        needed.extend(springs.colliders.iter().map(|collider| collider.node));
        for spring in &springs.springs {
            needed.extend(spring.joints.iter().map(|joint| joint.node));
            needed.extend(spring.center);
        }
        for constraint in &vrm.constraints {
            needed.extend([constraint.node, constraint.constraint.source()]);
        }
    }
    if let Some(pmx) = model.extensions.get::<Pmx>() {
        needed.extend(pmx.bones.iter().map(|bone| bone.node));
    }
    if let Some(unity) = model.extensions.get::<UnityAvatar>() {
        needed.extend(unity.swinging.iter().copied());
        needed.extend(unity.bones());
    }
    let has_rig = !needed.is_empty();
    for animation in &model.animations {
        needed.extend(
            animation
                .channels
                .iter()
                .map(|channel| channel.target)
                .filter(|&target| {
                    let node = model.node(target);
                    !has_rig || node.mesh.is_none() || node.skin.is_none()
                }),
        );
    }
    needed
}

impl Bones {
    pub(super) fn new(model: &Model, anatomy: &Anatomy) -> Bones {
        let needed = needed(model, anatomy);
        let mut index: FxHashMap<NodeId, usize> = FxHashMap::default();
        let mut nodes = Vec::new();
        for node in model.order() {
            let has_bone_above =
                std::iter::successors(model.node(node).parent, |&parent| model.node(parent).parent)
                    .any(|above| index.contains_key(&above));
            let leads_to_bone = || {
                let mut waiting = model.node(node).children.clone();
                while let Some(child) = waiting.pop() {
                    if needed.contains(&child) {
                        return true;
                    }
                    waiting.extend(&model.node(child).children);
                }
                false
            };
            if needed.contains(&node) || (has_bone_above && leads_to_bone()) {
                index.insert(node, nodes.len());
                nodes.push(node);
            }
        }
        let parents: Vec<Option<usize>> = nodes
            .iter()
            .map(|&node| {
                std::iter::successors(model.node(node).parent, |&parent| model.node(parent).parent)
                    .find_map(|above| index.get(&above).copied())
            })
            .collect();
        let world = model.world_transforms();
        let current: Vec<Mat4> = nodes.iter().map(|node| world[node.index()]).collect();
        let mut keys = KeyMaker::new();
        let mut human = vec![None; nodes.len()];
        for (bone, node) in anatomy.humanoid().bones() {
            if let Some(&at) = index.get(&node) {
                human[at] = Some(bone);
            }
        }
        let mut made: Vec<Option<Key>> = human
            .iter()
            .map(|human| human.map(|human: HumanBone| keys.make(human.name(), "bone")))
            .collect();
        for (at, node) in nodes.iter().enumerate() {
            if made[at].is_none() {
                let fallback = format!("bone-{}", at + 1);
                made[at] = Some(keys.make(&model.node(*node).name, &fallback));
            }
        }
        let mut bones = Bones {
            keys: made.into_iter().flatten().collect(),
            owners: vec![None; nodes.len()],
            rest: Vec::new(),
            residue: Vec::new(),
            above: Vec::new(),
            skins: Vec::new(),
            warnings: Vec::new(),
            nodes,
            index,
            parents,
            current,
            human,
        };
        bones.settle(model, &world);
        bones
    }

    fn settle(&mut self, model: &Model, world: &[Mat4]) {
        let mut pulls: Vec<f32> = vec![0.0; model.skins.len()];
        let mut meshes: Vec<Option<NodeId>> = vec![None; model.skins.len()];
        for (index, node) in model.nodes.iter().enumerate() {
            if let (Some(mesh), Some(skin)) = (node.mesh, node.skin) {
                pulls[skin.index()] += model.mesh(mesh).vertices.len() as f32;
                meshes[skin.index()].get_or_insert(NodeId(index as u32));
            }
        }
        let mut order: Vec<usize> = (0..model.skins.len()).collect();
        order.sort_by(|&one, &other| pulls[other].total_cmp(&pulls[one]));

        let rests_in_nodes = model.extensions.get::<Vrm>().is_some();
        let mut bound: Vec<Option<Mat4>> = vec![None; self.nodes.len()];
        for &skin in order.iter().filter(|_| !rests_in_nodes) {
            let held = &model.skins[skin];
            let place = skin_place(held, world, meshes[skin], self, &bound);
            for (joint, inverse) in held.joints.iter().zip(&held.inverse_bind) {
                if let Some(&at) = self.index.get(joint)
                    && inverse.determinant().abs() > f32::MIN_POSITIVE
                {
                    bound[at].get_or_insert(place * inverse.inverse());
                }
            }
        }
        let mut full: Vec<Mat4> = Vec::with_capacity(self.nodes.len());
        for at in 0..self.nodes.len() {
            let whole = bound[at].unwrap_or_else(|| match self.parents[at] {
                Some(parent) => full[parent] * self.current[parent].inverse() * self.current[at],
                None => self.current[at],
            });
            full.push(whole);
        }
        for (at, whole) in full.iter().enumerate() {
            let rest = rigid(*whole);
            self.rest.push(rest);
            self.residue.push(rest.inverse() * *whole);
            self.above.push(match self.parents[at] {
                Some(_) => Mat4::IDENTITY,
                None => {
                    let node = self.nodes[at];
                    model.parent_world(node, world)
                }
            });
        }
        self.skins = model
            .skins
            .iter()
            .map(|skin| {
                skin.joints
                    .iter()
                    .zip(&skin.inverse_bind)
                    .map(|(joint, inverse)| match self.index.get(joint) {
                        Some(&at) => full[at] * *inverse,
                        None => Mat4::IDENTITY,
                    })
                    .collect()
            })
            .collect();
        if !rests_in_nodes {
            self.report_twisted(model);
        }
        self.report_skewed();
    }

    fn report_twisted(&mut self, model: &Model) {
        for (skin, matrices) in model.skins.iter().zip(&self.skins) {
            let Some(first) = matrices.first() else {
                continue;
            };
            let error = matrices
                .iter()
                .flat_map(|matrix| (*matrix - *first).to_cols_array())
                .fold(0.0f32, |error, value| error.max(value.abs()));
            if error > VISIBLE_ERROR {
                self.warnings.push(format!(
                    "skin \"{}\" was bound in another pose, up to {error:.3} away",
                    skin.name
                ));
            }
        }
    }

    fn report_skewed(&mut self) {
        let is_skewed = self.residue.iter().any(|residue| {
            let scale = Transform::from_matrix(*residue).scale;
            (scale.max_element() - scale.min_element()).abs() > VISIBLE_ERROR * scale.max_element()
        });
        if is_skewed {
            self.warnings.push(
                "bones scaled unevenly were straightened, so they bend slightly differently"
                    .to_owned(),
            );
        }
    }

    pub(super) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(super) fn index(&self, node: NodeId) -> Option<usize> {
        self.index.get(&node).copied()
    }

    pub(super) fn parent(&self, at: usize) -> Option<usize> {
        self.parents[at]
    }

    pub(super) fn human(&self, at: usize) -> Option<HumanBone> {
        self.human[at]
    }

    pub(super) fn find(&self, human: HumanBone) -> Option<usize> {
        self.human.iter().position(|held| *held == Some(human))
    }

    pub(super) fn key(&self, at: usize) -> &Key {
        &self.keys[at]
    }

    pub(super) fn rest(&self, at: usize) -> Mat4 {
        self.rest[at]
    }

    pub(super) fn position(&self, at: usize) -> Vec3 {
        self.rest[at].w_axis.truncate()
    }

    pub(super) fn skin(&self, skin: SkinId) -> &[Mat4] {
        &self.skins[skin.index()]
    }

    pub(super) fn holder(&self, model: &Model, node: NodeId) -> Option<usize> {
        std::iter::successors(Some(node), |&node| model.node(node).parent)
            .find_map(|node| self.index(node))
    }

    pub(super) fn hanging(&self, model: &Model, node: NodeId, world: &[Mat4]) -> Mat4 {
        match self.holder(model, node) {
            Some(at) => {
                self.rest[at] * self.residue[at] * self.current[at].inverse() * world[node.index()]
            }
            None => world[node.index()],
        }
    }

    pub(super) fn local_point(&self, at: usize, point: Vec3) -> Vec3 {
        self.residue[at].transform_point3(point)
    }

    pub(super) fn local_length(&self, at: usize, length: f32) -> f32 {
        length
            * Transform::from_matrix(self.residue[at])
                .scale
                .abs()
                .max_element()
    }

    pub(super) fn frames(&self, at: usize) -> (Mat4, Mat4) {
        let above = match self.parents[at] {
            Some(parent) => self.residue[parent],
            None => self.above[at],
        };
        (above, self.residue[at])
    }

    pub(super) fn place(&self, at: usize) -> ElementRef {
        let key = self.keys[at].clone();
        match &self.owners[at] {
            Some(part) => part.element(key),
            None => ElementRef::body(key),
        }
    }

    pub(super) fn node_place(&self, node: NodeId) -> Option<ElementRef> {
        self.index(node).map(|at| self.place(at))
    }

    fn local(&self, at: usize, worlds: &[Mat4]) -> Transform {
        let above = self.parents[at].map_or(Mat4::IDENTITY, |parent| worlds[parent]);
        Transform::from_matrix(above.inverse() * worlds[at])
    }

    pub(super) fn bone(&self, model: &Model, at: usize) -> Bone {
        let node = self.nodes[at];
        let local = self.local(at, &self.rest);
        let held = model
            .extensions
            .get::<Pmx>()
            .and_then(|pmx| pmx.bones.iter().find(|bone| bone.node == node));
        let mut names = Names::new();
        if let Some(english) = held
            .map(|bone| bone.english_name.clone())
            .filter(|name| !name.is_empty())
        {
            names.insert(Key::new(ENGLISH).expect("the name is a key"), english);
        }
        Bone {
            names,
            parent: self.parents[at].map(|parent| {
                let key = self.keys[parent].clone();
                match self.owners[parent] == self.owners[at] {
                    true => ElementRef::local(key),
                    false => self.place(parent),
                }
            }),
            translation: settled(local.translation),
            rotation: match local.rotation.is_near_identity() {
                true => Quat::IDENTITY,
                false => local.rotation,
            },
            tail: held.and_then(|bone| match bone.tail {
                rikka_mmd::PmxTail::Offset(offset) if offset != Vec3::ZERO => Some(offset),
                _ => None,
            }),
            human: self.human[at],
            ..Bone::new(self.keys[at].clone(), model.node(node).name.clone(), None)
        }
    }

    pub(super) fn saved_pose(&self) -> Option<Pose> {
        let mut moved = Vec::new();
        for at in 0..self.len() {
            let unscaled = self.current[at] * self.residue[at].inverse();
            if !is_same(unscaled, self.rest[at]) {
                moved.push(at);
            }
        }
        if moved.is_empty() {
            return None;
        }
        let worlds: Vec<Mat4> = (0..self.len())
            .map(|at| self.current[at] * self.residue[at].inverse())
            .collect();
        let bones = (0..self.len())
            .filter_map(|at| {
                let (posed, rest) = (self.local(at, &worlds), self.local(at, &self.rest));
                (!is_same(posed.to_matrix(), rest.to_matrix())).then(|| {
                    let transform = BoneTransform {
                        translation: posed.translation,
                        rotation: posed.rotation,
                        scale: posed.scale,
                    };
                    (self.place(at), transform)
                })
            })
            .collect();
        Some(Pose {
            name: "Original".to_owned(),
            bones,
            ..Pose::default()
        })
    }

    pub(super) fn hand_out(
        &mut self,
        users: &[BTreeSet<PartRef>],
        may_own: impl Fn(&PartRef) -> bool,
        together: &[Vec<usize>],
    ) {
        let mut below = users.to_vec();
        for at in (0..self.len()).rev() {
            if let Some(parent) = self.parents[at] {
                let held = below[at].clone();
                below[parent].extend(held);
            }
        }
        let mut owners: Vec<Option<PartRef>> = vec![None; self.len()];
        for at in 0..self.len() {
            let above = self.parents[at].and_then(|parent| owners[parent].clone());
            let is_free = self.human[at].is_none();
            owners[at] = match below[at].iter().next() {
                None => above,
                Some(only) if below[at].len() == 1 && is_free && may_own(only) => match &above {
                    Some(holder) if holder != only => None,
                    _ => Some(only.clone()),
                },
                Some(_) => None,
            };
        }
        loop {
            let mut kept = owners.clone();
            for group in together {
                let first = group.first().and_then(|&at| kept[at].clone());
                if group.iter().any(|&at| kept[at] != first) {
                    for &at in group {
                        kept[at] = None;
                    }
                }
            }
            for at in 0..self.len() {
                if kept[at].is_none() {
                    let mut above = self.parents[at];
                    while let Some(parent) = above {
                        kept[parent] = None;
                        above = self.parents[parent];
                    }
                }
            }
            if kept == owners {
                break;
            }
            owners = kept;
        }
        self.owners = owners;
    }

    pub(super) fn body_name(&self, at: usize) -> String {
        ElementRef {
            scope: Scope::Owner(Owner::Body),
            key: self.keys[at].clone(),
        }
        .to_string()
    }
}

fn settled(vector: Vec3) -> Vec3 {
    vector + Vec3::ZERO
}

fn skin_place(
    skin: &rikka_model_core::Skin,
    world: &[Mat4],
    mesh: Option<NodeId>,
    bones: &Bones,
    bound: &[Option<Mat4>],
) -> Mat4 {
    let known = skin
        .joints
        .iter()
        .zip(&skin.inverse_bind)
        .find_map(|(joint, inverse)| {
            let at = bones.index(*joint)?;
            Some(bound[at]? * *inverse)
        });
    if let Some(known) = known {
        return known;
    }
    let places: Vec<Mat4> = skin
        .joints
        .iter()
        .zip(&skin.inverse_bind)
        .map(|(joint, inverse)| world[joint.index()] * *inverse)
        .collect();
    let Some(&first) = places.first() else {
        return Mat4::IDENTITY;
    };
    if places.iter().all(|place| is_same(first, *place)) {
        return first;
    }
    let mesh = mesh.map(|mesh| world[mesh.index()]);
    match mesh.filter(|mesh| places.iter().any(|place| is_same(*mesh, *place))) {
        Some(mesh) => mesh,
        None => first,
    }
}
