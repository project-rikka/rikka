use glam::{Mat4, Quat, Vec3};
use rikka_model_core::NodeId;

pub(crate) const FLOOR_GROUP: u8 = 15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum PartShape {
    Sphere { radius: f32 },
    Box { half_extents: Vec3 },
    Capsule { radius: f32, half_height: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PartMotion {
    Follow,
    Simulate,
    SimulateRotation,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RigidPart {
    pub node: Option<NodeId>,
    pub shape: PartShape,
    pub position: Vec3,
    pub rotation: Quat,
    pub mass: f32,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub friction: f32,
    pub restitution: f32,
    pub group: u8,
    pub mask: u16,
    pub motion: PartMotion,
    pub offset: Mat4,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub lower: f32,
    pub upper: f32,
}

impl Span {
    pub(crate) const LOCKED: Span = Span {
        lower: 0.0,
        upper: 0.0,
    };

    pub(crate) fn around(reach: f32) -> Span {
        Span {
            lower: -reach,
            upper: reach,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct JointPart {
    pub bodies: (usize, usize),
    pub position: Vec3,
    pub rotation: Quat,
    pub linear: [Span; 3],
    pub angular: [Span; 3],
    pub linear_spring: Vec3,
    pub angular_spring: Vec3,
}

#[derive(Clone, Debug)]
pub(crate) struct RigidRig {
    pub parts: Vec<RigidPart>,
    pub joints: Vec<JointPart>,
    pub length_unit: f32,
}

impl RigidRig {
    pub(crate) fn attach(mut self, rest: &[Mat4]) -> RigidRig {
        for part in &mut self.parts {
            let world = Mat4::from_rotation_translation(part.rotation, part.position);
            let bone = part
                .node
                .and_then(|node| rest.get(node.index()))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            part.offset = bone.inverse() * world;
        }
        self
    }
}
