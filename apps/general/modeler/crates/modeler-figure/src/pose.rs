use std::collections::BTreeMap;

use glam::{Affine3A, EulerRot, Mat3, Quat, Vec3};
use rikka_rk3d::{
    Array, BoneTransform, Document, ElementRef, Key, Mesh, MorphShape, Owner, Part, PartRef, Pose,
    Resolved, Result, Scope,
};

use crate::PARALLEL;
use crate::bones::Bones;
use crate::worn::morph_by;

/// Degrees around x, then y, then z.
#[must_use]
pub fn rotation(degrees: Vec3) -> Quat {
    let [x, y, z] = degrees.to_array().map(f32::to_radians);
    Quat::from_euler(EulerRot::ZYX, z, y, x)
}

/// A bone turned from its rest by degrees around the axes of the model: x to the figure's left,
/// y up, z forwards.
#[must_use]
pub fn turned(bones: &Bones, bone: &ElementRef, degrees: Vec3) -> Option<BoneTransform> {
    let spot = bones.get(bone)?;
    let above = spot.parent.as_ref().and_then(|parent| bones.get(parent));
    let parent = above.map_or(Quat::IDENTITY, |above| {
        above.world.to_scale_rotation_translation().1
    });
    let turn = rotation(degrees);
    let (_, rest, translation) = spot.local.to_scale_rotation_translation();
    Some(BoneTransform {
        translation,
        rotation: (parent.inverse() * turn * parent * rest).normalize(),
        scale: Vec3::ONE,
    })
}

/// Where a pose moves every bone.
#[derive(Clone, Debug)]
pub struct Stance {
    bones: Bones,
    worlds: BTreeMap<ElementRef, Affine3A>,
}

impl Stance {
    #[must_use]
    pub fn new(document: &Document, pose: &Pose) -> Stance {
        let bones = Bones::of(document);
        let worlds = moves(&bones, pose);
        Stance { bones, worlds }
    }

    /// How every point of a part moves away from its rest.
    #[must_use]
    pub fn skins(&self, place: &PartRef, part: &Part) -> Vec<Affine3A> {
        let attach = part.definition.attach.as_ref();
        skins(&part.mesh, place, attach, &self.bones, &self.worlds)
    }
}

fn moves(bones: &Bones, pose: &Pose) -> BTreeMap<ElementRef, Affine3A> {
    let home = Scope::Owner(Owner::Body);
    let changed: BTreeMap<ElementRef, Affine3A> = pose
        .bones
        .iter()
        .map(|(bone, transform)| {
            let local = Affine3A::from_scale_rotation_translation(
                transform.scale,
                transform.rotation,
                transform.translation,
            );
            (bone.resolved(&home), local)
        })
        .collect();
    let mut worlds: BTreeMap<ElementRef, Affine3A> = BTreeMap::new();
    for (name, spot) in bones.iter() {
        let above = spot
            .parent
            .as_ref()
            .and_then(|parent| worlds.get(parent))
            .copied()
            .unwrap_or(Affine3A::IDENTITY);
        worlds.insert(
            name.clone(),
            above * *changed.get(name).unwrap_or(&spot.local),
        );
    }
    worlds
}

fn skins(
    mesh: &Mesh,
    place: &PartRef,
    attach: Option<&ElementRef>,
    bones: &Bones,
    worlds: &BTreeMap<ElementRef, Affine3A>,
) -> Vec<Affine3A> {
    let home = Scope::Part(place.clone());
    let skin = |bone: &ElementRef| {
        let bone = bone.resolved(&home);
        match (bones.get(&bone), worlds.get(&bone)) {
            (Some(spot), Some(world)) => *world * spot.world.inverse(),
            _ => Affine3A::IDENTITY,
        }
    };
    let whole = attach.map_or(Affine3A::IDENTITY, skin);
    let Some(weights) = &mesh.weights else {
        return vec![whole; mesh.point_count()];
    };
    let joints: Vec<Affine3A> = weights.joints.iter().map(skin).collect();
    let points: Vec<u32> = (0..mesh.point_count() as u32).collect();
    PARALLEL.map(&points, |&point| {
        let mut matrix = Mat3::ZERO;
        let mut offset = Vec3::ZERO;
        let mut total = 0.0;
        for (joint, weight) in weights.row(point as usize) {
            let joint = joints[usize::from(joint)];
            matrix += Mat3::from(joint.matrix3) * weight;
            offset += Vec3::from(joint.translation) * weight;
            total += weight;
        }
        match total > 1e-6 {
            true => Affine3A::from_mat3_translation(matrix * (1.0 / total), offset / total),
            false => whole,
        }
    })
}

fn moved(mesh: &mut Mesh, skins: &[Affine3A], extra: &BTreeMap<Key, f32>) {
    let mut positions = mesh.positions.to_vec();
    for morph in &mesh.morphs {
        let Some(&weight) = extra.get(&morph.key).filter(|weight| **weight != 0.0) else {
            continue;
        };
        morph_by(mesh, &morph.shape, weight, &mut positions);
    }
    for (position, skin) in positions.iter_mut().zip(skins) {
        *position = skin.transform_point3(*position);
    }
    let turn =
        |point: usize, value: Vec3| Vec3::from(skins[point].matrix3 * glam::Vec3A::from(value));
    if !mesh.normals.is_empty() {
        let normals: Array<Vec3> = mesh
            .normals
            .iter()
            .zip(mesh.corners.iter())
            .map(|(&normal, &point)| turn(point as usize, normal).normalize_or(normal))
            .collect();
        mesh.normals = normals;
    }
    let mut morphs = std::mem::take(&mut mesh.morphs);
    let turn_shape = |shape: &mut MorphShape| {
        shape.positions = shape
            .points
            .iter()
            .zip(shape.positions.iter())
            .map(|(&id, &delta)| match mesh.point_index(id) {
                Some(point) => turn(point, delta),
                None => delta,
            })
            .collect();
    };
    for morph in &mut morphs {
        turn_shape(&mut morph.shape);
        morph
            .between
            .values_mut()
            .for_each(|between| turn_shape(&mut between.shape));
    }
    mesh.morphs = morphs;
    mesh.positions = positions.into();
}

fn extra_morphs(
    document: &Document,
    resolved: &Resolved,
    pose: &Pose,
) -> BTreeMap<ElementRef, f32> {
    let expressed = document.expressed(resolved, &pose.expressions);
    expressed
        .morphs
        .into_iter()
        .filter_map(|(morph, value)| {
            let before = resolved.morphs.get(&morph).copied().unwrap_or(0.0);
            (value != before).then_some((morph, value - before))
        })
        .collect()
}

/// A copy that rests in the pose: surfaces, normals, morphs and bones are all moved, so that
/// whatever looks at it needs to know nothing about poses.
pub fn posed(document: &Document, outfit: Option<&Key>, pose: &Pose) -> Result<Document> {
    let stance = Stance::new(document, pose);
    let resolved = document.resolve(outfit)?;
    let extra = extra_morphs(document, &resolved, pose);
    let mut result = document.clone();
    for place in resolved.parts.keys() {
        let Some(part) = result.part_mut(place) else {
            continue;
        };
        let extra: BTreeMap<Key, f32> = extra
            .iter()
            .filter(|(morph, _)| morph.scope == Scope::Part(place.clone()))
            .map(|(morph, value)| (morph.key.clone(), *value))
            .collect();
        let skins = stance.skins(place, part);
        moved(&mut part.mesh, &skins, &extra);
    }
    let Stance { bones, worlds } = stance;
    let rest = |name: &ElementRef, bone: &mut rikka_rk3d::Bone| {
        let Some(world) = worlds.get(name) else {
            return;
        };
        let above = bones
            .get(name)
            .and_then(|spot| worlds.get(spot.parent.as_ref()?))
            .copied()
            .unwrap_or(Affine3A::IDENTITY);
        let (_, rotation, translation) = (above.inverse() * *world).to_scale_rotation_translation();
        (bone.rotation, bone.translation) = (rotation.normalize(), translation);
    };
    for bone in &mut result.body.skeleton.bones {
        rest(&ElementRef::body(bone.key.clone()), bone);
    }
    for place in resolved.parts.keys() {
        if let Some(part) = result.part_mut(place) {
            for bone in &mut part.definition.bones {
                rest(&place.element(bone.key.clone()), bone);
            }
        }
    }
    Ok(result)
}
