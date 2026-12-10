use glam::Mat4;
use rikka_mmd::{MMD_UNIT_SCALE, Pmx, PmxLimits, PmxPhysics, PmxShape};

use super::rigid::{JointPart, PartMotion, PartShape, RigidPart, RigidRig, Span};

pub(super) fn rig(pmx: &Pmx) -> RigidRig {
    let parts: Vec<RigidPart> = pmx
        .rigid_bodies
        .iter()
        .map(|body| RigidPart {
            node: body
                .bone
                .and_then(|bone| pmx.bones.get(bone))
                .map(|bone| bone.node),
            shape: match body.shape {
                PmxShape::Sphere => PartShape::Sphere {
                    radius: body.size.x,
                },
                PmxShape::Box => PartShape::Box {
                    half_extents: body.size,
                },
                PmxShape::Capsule => PartShape::Capsule {
                    radius: body.size.x,
                    half_height: body.size.y * 0.5,
                },
            },
            position: body.position,
            rotation: body.rotation.normalize(),
            mass: body.mass,
            linear_damping: body.linear_damping,
            angular_damping: body.angular_damping,
            friction: body.friction,
            restitution: body.restitution,
            group: body.group.min(15),
            mask: body.collision_mask,
            motion: match body.physics {
                _ if body.mass <= 0.0 => PartMotion::Follow,
                PmxPhysics::Static => PartMotion::Follow,
                PmxPhysics::Dynamic => PartMotion::Simulate,
                PmxPhysics::DynamicOnBone => PartMotion::SimulateRotation,
            },
            offset: Mat4::IDENTITY,
        })
        .collect();
    let joints = pmx
        .joints
        .iter()
        .filter_map(|joint| {
            let (Some(a), Some(b)) = joint.bodies else {
                return None;
            };
            (a != b && a < parts.len() && b < parts.len()).then(|| JointPart {
                bodies: (a, b),
                position: joint.position,
                rotation: joint.rotation.normalize(),
                linear: spans(joint.translation_limits),
                angular: spans(joint.rotation_limits),
                linear_spring: joint.translation_spring,
                angular_spring: joint.rotation_spring,
            })
        })
        .collect();
    RigidRig {
        parts,
        joints,
        length_unit: MMD_UNIT_SCALE,
    }
}

fn spans(limits: PmxLimits) -> [Span; 3] {
    std::array::from_fn(|axis| Span {
        lower: limits.lower[axis],
        upper: limits.upper[axis],
    })
}
