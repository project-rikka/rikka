use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use rikka_model_core::Transform;
use rikka_rk3d::{Bone, BoneTransform, Document, ElementRef, Key, Owner, Pose, Resolved, Scope};
use rustc_hash::FxHashMap;

struct RigBone<'a> {
    place: ElementRef,
    bone: &'a Bone,
    parent: Option<usize>,
}

pub(crate) struct Rig<'a> {
    document: &'a Document,
    bones: Vec<RigBone<'a>>,
    index: FxHashMap<ElementRef, usize>,
    bound: Vec<Mat4>,
    rest: Vec<Mat4>,
    shown: Vec<Mat4>,
    baked: Option<Vec<Mat4>>,
    axes: Vec<Quat>,
}

fn matrix(transform: &BoneTransform) -> Mat4 {
    Mat4::from_scale_rotation_translation(
        transform.scale,
        transform.rotation,
        transform.translation,
    )
}

fn at_rest(bone: &Bone) -> BoneTransform {
    BoneTransform {
        translation: bone.translation,
        rotation: bone.rotation.normalize(),
        scale: Vec3::ONE,
    }
}

fn without_scale(matrix: Mat4) -> Mat4 {
    let placed = Transform::from_matrix(matrix);
    Mat4::from_rotation_translation(placed.rotation, placed.translation)
}

fn rotation(matrix: Mat4) -> Quat {
    Transform::from_matrix(matrix).rotation
}

impl<'a> Rig<'a> {
    pub(crate) fn new(document: &'a Document, resolved: &Resolved) -> Rig<'a> {
        let placed = |scope: &Scope, key: &Key| ElementRef {
            scope: scope.clone(),
            key: key.clone(),
        };
        let body = Scope::Owner(Owner::Body);
        let mut listed: Vec<(ElementRef, &'a Bone)> = document
            .body
            .skeleton
            .bones
            .iter()
            .map(|bone| (placed(&body, &bone.key), bone))
            .collect();
        for place in document.with_requirements(resolved.parts.keys().cloned()) {
            if let Some(part) = document.part(&place) {
                let home = Scope::Part(place);
                let bones = &part.definition.bones;
                listed.extend(bones.iter().map(|bone| (placed(&home, &bone.key), bone)));
            }
        }
        let mut rig = Rig {
            document,
            bones: Vec::with_capacity(listed.len()),
            index: FxHashMap::default(),
            bound: Vec::new(),
            rest: Vec::new(),
            shown: Vec::new(),
            baked: None,
            axes: vec![Quat::IDENTITY; listed.len()],
        };
        rig.arrange(&listed);
        rig.bound = rig.worlds(|_, bone| at_rest(bone));
        rig.rest = rig.bound.clone();
        rig.shown = rig.bound.clone();
        rig
    }

    fn arrange(&mut self, listed: &[(ElementRef, &'a Bone)]) {
        let places: FxHashMap<&ElementRef, usize> = listed
            .iter()
            .enumerate()
            .map(|(at, (place, _))| (place, at))
            .collect();
        let parent = |at: usize| {
            let (place, bone) = &listed[at];
            let parent = bone.parent.as_ref()?.resolved(&place.scope);
            places.get(&parent).copied()
        };
        for at in 0..listed.len() {
            let mut chain = Vec::new();
            let mut next = Some(at);
            while let Some(at) = next
                && !self.index.contains_key(&listed[at].0)
                && !chain.contains(&at)
            {
                chain.push(at);
                next = parent(at);
            }
            for at in chain.into_iter().rev() {
                let (place, bone) = &listed[at];
                let parent =
                    parent(at).and_then(|parent| self.index.get(&listed[parent].0).copied());
                self.index.insert(place.clone(), self.bones.len());
                self.bones.push(RigBone {
                    place: place.clone(),
                    bone,
                    parent,
                });
            }
        }
    }

    fn worlds(&self, local: impl Fn(&ElementRef, &Bone) -> BoneTransform) -> Vec<Mat4> {
        let mut worlds: Vec<Mat4> = Vec::with_capacity(self.bones.len());
        for held in &self.bones {
            let above = held.parent.map_or(Mat4::IDENTITY, |parent| worlds[parent]);
            worlds.push(above * matrix(&local(&held.place, held.bone)));
        }
        worlds
    }

    pub(crate) fn pose(
        &mut self,
        pose: Option<&Pose>,
        shapes: &BTreeMap<Key, f32>,
        is_baked: bool,
    ) {
        let home = Scope::Owner(Owner::Body);
        let mut moves: Vec<(ElementRef, BoneTransform)> = Vec::new();
        for (key, shape) in &self.document.body.definition.shapes {
            let value = shapes.get(key).copied().unwrap_or(shape.default);
            if value != 0.0 {
                moves.extend(shape.bones.iter().map(|bind| {
                    let moved = BoneTransform {
                        translation: bind.translation * value,
                        rotation: Quat::IDENTITY.slerp(bind.rotation, value),
                        scale: Vec3::ONE.lerp(bind.scale, value),
                    };
                    (bind.bone.resolved(&home), moved)
                }));
            }
        }
        if pose.is_none() && moves.is_empty() {
            return;
        }
        let worlds = self.worlds(|place, bone| {
            let mut local = pose
                .and_then(|pose| pose.bones.get(place))
                .copied()
                .unwrap_or_else(|| at_rest(bone));
            for (_, moved) in moves.iter().filter(|(moved, _)| moved == place) {
                local.translation += moved.translation;
                local.rotation = (local.rotation * moved.rotation).normalize();
                local.scale *= moved.scale;
            }
            local
        });
        if is_baked {
            let skin = worlds
                .iter()
                .zip(&self.bound)
                .map(|(moved, bound)| *moved * bound.inverse());
            self.baked = Some(skin.collect());
            self.rest = worlds.into_iter().map(without_scale).collect();
            self.shown = self.rest.clone();
        } else {
            self.shown = worlds;
        }
    }

    pub(crate) fn straighten(&mut self) {
        for index in 0..self.bones.len() {
            let turn = rotation(self.rest[index]);
            self.axes[index] = turn;
            let back = Mat4::from_quat(turn.inverse());
            self.rest[index] *= back;
            self.shown[index] *= back;
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.bones.len()
    }

    pub(crate) fn index(&self, bone: &ElementRef) -> Option<usize> {
        self.index.get(bone).copied()
    }

    pub(crate) fn place(&self, index: usize) -> &ElementRef {
        &self.bones[index].place
    }

    pub(crate) fn bone(&self, index: usize) -> &'a Bone {
        self.bones[index].bone
    }

    pub(crate) fn parent(&self, index: usize) -> Option<usize> {
        self.bones[index].parent
    }

    pub(crate) fn children(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        (index + 1..self.bones.len()).filter(move |&child| self.parent(child) == Some(index))
    }

    pub(crate) fn rest(&self, index: usize) -> Mat4 {
        self.rest[index]
    }

    pub(crate) fn position(&self, index: usize) -> Vec3 {
        self.rest[index].w_axis.truncate()
    }

    pub(crate) fn local(&self, index: usize) -> Transform {
        let above = self
            .parent(index)
            .map_or(Mat4::IDENTITY, |parent| self.shown[parent]);
        Transform::from_matrix(above.inverse() * self.shown[index])
    }

    pub(crate) fn axes(&self, index: usize) -> Quat {
        self.axes[index]
    }

    pub(crate) fn parent_axes(&self, index: usize) -> Quat {
        self.parent(index)
            .map_or(Quat::IDENTITY, |parent| self.axes[parent])
    }

    pub(crate) fn baked(&self) -> Option<&[Mat4]> {
        self.baked.as_deref()
    }

    pub(crate) fn follow(&self, index: Option<usize>) -> Mat4 {
        match (index, &self.baked) {
            (Some(index), Some(baked)) => baked[index],
            _ => Mat4::IDENTITY,
        }
    }
}
