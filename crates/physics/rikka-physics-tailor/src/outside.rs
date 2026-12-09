use std::f32::consts::PI;

use glam::{Mat3, Mat4, Vec3};
use rikka_humanoid::Anatomy;
use rikka_model_core::{HumanBone, NodeId};

use crate::PARALLEL;
use crate::asset::{Body, BodyShape, Limb, Piece, PieceKind};

const COVERED: f32 = 0.5;
const CLEAR: f32 = 0.15;
const AXIS_SAMPLES: usize = 5;

pub(crate) fn limbs(anatomy: &Anatomy, nodes: usize) -> Vec<Option<Limb>> {
    (0..nodes)
        .map(|node| anatomy.region(NodeId(node as u32)).map(limb_of))
        .collect()
}

fn limb_of(bone: HumanBone) -> Limb {
    let mut within = Some(bone);
    while let Some(bone) = within {
        match bone {
            HumanBone::LeftShoulder => return Limb::LeftArm,
            HumanBone::RightShoulder => return Limb::RightArm,
            HumanBone::LeftUpperLeg => return Limb::LeftLeg,
            HumanBone::RightUpperLeg => return Limb::RightLeg,
            HumanBone::Neck => return Limb::Head,
            _ => within = bone.parent(),
        }
    }
    Limb::Torso
}

pub(crate) fn outside(
    pieces: &mut [Piece],
    body: &Body,
    limbs: &[Option<Limb>],
    rest_worlds: &[Mat4],
) {
    let samples: Vec<(Limb, Vec3)> = body
        .colliders
        .iter()
        .filter_map(|collider| {
            let limb = limbs.get(collider.node.index()).copied().flatten()?;
            Some((limb, collider.placed(rest_worlds)))
        })
        .flat_map(|(limb, shape)| samples(&shape).into_iter().map(move |point| (limb, point)))
        .collect();
    for piece in pieces
        .iter_mut()
        .filter(|piece| piece.kind == PieceKind::Sheet)
    {
        let corners: Vec<[Vec3; 3]> = piece
            .triangles
            .iter()
            .map(|triangle| triangle.map(|corner| piece.particles[corner as usize].rest))
            .collect();
        let wound = PARALLEL.map(&samples, |(_, point)| winding(&corners, *point));
        let mut most = [f32::MIN; Limb::ALL.len()];
        let mut least = [f32::MAX; Limb::ALL.len()];
        for ((limb, _), wound) in samples.iter().zip(wound) {
            most[*limb as usize] = most[*limb as usize].max(wound);
            least[*limb as usize] = least[*limb as usize].min(wound);
        }
        let encloses = most.iter().any(|wound| *wound >= COVERED);
        piece.outside = Limb::ALL
            .into_iter()
            .filter(|limb| {
                let (most, least) = (most[*limb as usize], least[*limb as usize]);
                encloses && most >= least && most < CLEAR && least > -CLEAR
            })
            .collect();
    }
}

fn winding(corners: &[[Vec3; 3]], point: Vec3) -> f32 {
    let turns: f32 = corners
        .iter()
        .map(|corners| {
            let [a, b, c] = corners.map(|corner| corner - point);
            let (la, lb, lc) = (a.length(), b.length(), c.length());
            let facing = a.dot(b.cross(c));
            let level = la * lb * lc + a.dot(b) * lc + a.dot(c) * lb + b.dot(c) * la;
            2.0 * facing.atan2(level)
        })
        .sum();
    turns / (4.0 * PI)
}

fn samples(shape: &BodyShape) -> Vec<Vec3> {
    match shape {
        BodyShape::Tapered { ends, .. } => (0..AXIS_SAMPLES)
            .map(|step| ends[0].lerp(ends[1], step as f32 / (AXIS_SAMPLES - 1) as f32))
            .collect(),
        BodyShape::Hull { planes } => {
            let mut normal = Mat3::ZERO;
            let mut offset = Vec3::ZERO;
            for (direction, distance) in planes {
                normal += Mat3::from_cols(
                    *direction * direction.x,
                    *direction * direction.y,
                    *direction * direction.z,
                );
                offset += *direction * *distance;
            }
            if normal.determinant().abs() > 1e-9 {
                vec![normal.inverse() * offset]
            } else {
                Vec::new()
            }
        }
    }
}
