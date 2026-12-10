use std::collections::HashMap;
use std::f32::consts::PI;

use glam::{Mat4, Quat, Vec3};
use rikka_humanoid::Anatomy;
use rikka_model_core::{HumanBone, Model, NodeId};

use super::nearest_on_segment;
use super::rigid::{FLOOR_GROUP, JointPart, PartMotion, PartShape, RigidPart, RigidRig, Span};
use super::skin::{RestVertex, rest_vertices};

const SWING_GROUP: u8 = 0;
const BODY_GROUP: u8 = 1;
const ANCHOR_RADIUS: f32 = 0.005;
const SHORTEST_SEGMENT: f32 = 0.005;
const TIP_LENGTH: f32 = 0.05;
const BODY_FRICTION: f32 = 0.5;
const BODY_RADII: (f32, f32) = (0.015, 0.25);
const BODY_QUANTILE: f32 = 0.4;
const FARTHEST_SKIN: f32 = 0.4;

const SEGMENTS: [(HumanBone, &[HumanBone]); 15] = [
    (HumanBone::Hips, &[HumanBone::Spine]),
    (
        HumanBone::Spine,
        &[HumanBone::Chest, HumanBone::UpperChest, HumanBone::Neck],
    ),
    (HumanBone::Chest, &[HumanBone::UpperChest, HumanBone::Neck]),
    (HumanBone::UpperChest, &[HumanBone::Neck]),
    (HumanBone::Neck, &[HumanBone::Head]),
    (HumanBone::LeftUpperArm, &[HumanBone::LeftLowerArm]),
    (HumanBone::LeftLowerArm, &[HumanBone::LeftHand]),
    (HumanBone::RightUpperArm, &[HumanBone::RightLowerArm]),
    (HumanBone::RightLowerArm, &[HumanBone::RightHand]),
    (HumanBone::LeftUpperLeg, &[HumanBone::LeftLowerLeg]),
    (HumanBone::LeftLowerLeg, &[HumanBone::LeftFoot]),
    (HumanBone::RightUpperLeg, &[HumanBone::RightLowerLeg]),
    (HumanBone::RightLowerLeg, &[HumanBone::RightFoot]),
    (HumanBone::LeftFoot, &[HumanBone::LeftToes]),
    (HumanBone::RightFoot, &[HumanBone::RightToes]),
];

#[derive(Clone, Copy, Debug)]
struct Style {
    mass: f32,
    damping: (f32, f32),
    thickness: f32,
    radii: (f32, f32),
    swing: f32,
    twist: f32,
    spring: f32,
}

const STRAND: Style = Style {
    mass: 0.2,
    damping: (0.5, 0.6),
    thickness: 0.2,
    radii: (0.004, 0.025),
    swing: degrees(35.0),
    twist: degrees(6.0),
    spring: 1.0,
};

const FLESH: Style = Style {
    mass: 0.5,
    damping: (0.7, 0.8),
    thickness: 0.5,
    radii: (0.02, 0.06),
    swing: degrees(10.0),
    twist: degrees(3.0),
    spring: 12.0,
};

const fn degrees(angle: f32) -> f32 {
    angle * PI / 180.0
}

pub(super) fn rig(model: &Model, anatomy: &Anatomy, rest: &[Mat4]) -> RigidRig {
    let mut rig = RigidRig {
        parts: Vec::new(),
        joints: Vec::new(),
        length_unit: 1.0,
    };
    if anatomy.swings().is_empty() {
        return rig;
    }
    let position = |node: NodeId| {
        rest.get(node.index())
            .map_or(Vec3::ZERO, |world| world.w_axis.truncate())
    };
    let vertices = rest_vertices(model, rest);
    add_body(&mut rig, anatomy, &vertices, position);
    let mut parts_of: HashMap<NodeId, usize> = HashMap::new();
    let mut anchors: HashMap<Option<NodeId>, usize> = HashMap::new();
    for swing in anatomy.swings() {
        let style = match swing.is_flesh() {
            true => FLESH,
            false => STRAND,
        };
        let members = swing.nodes();
        for &node in members {
            let parent = model.node(node).parent;
            let holder = match parent.and_then(|parent| parts_of.get(&parent)) {
                Some(part) => *part,
                None => {
                    let anchor = swing.anchor().or(parent);
                    let at = anchor.map_or_else(|| position(node), position);
                    *anchors
                        .entry(anchor)
                        .or_insert_with(|| add_anchor(&mut rig, anchor, at))
                }
            };
            let head = position(node);
            let children = &model.node(node).children;
            let tip = children
                .iter()
                .find(|child| members.contains(child))
                .or_else(|| children.first())
                .map(|child| position(*child))
                .unwrap_or_else(|| {
                    let from = parent.map_or(head + Vec3::Y, position);
                    head + (head - from).normalize_or(Vec3::NEG_Y) * TIP_LENGTH
                });
            let (direction, length) = match (tip - head).length() {
                length if length >= SHORTEST_SEGMENT => ((tip - head) / length, length),
                _ => {
                    let from = parent.map_or(head + Vec3::Y, position);
                    ((head - from).normalize_or(Vec3::NEG_Y), SHORTEST_SEGMENT)
                }
            };
            let radius = (length * style.thickness).clamp(style.radii.0, style.radii.1);
            let part = rig.parts.len();
            rig.parts.push(RigidPart {
                node: Some(node),
                shape: PartShape::Capsule {
                    radius,
                    half_height: (length * 0.5 - radius).max(0.0),
                },
                position: head + direction * (length * 0.5),
                rotation: Quat::from_rotation_arc(Vec3::Y, direction),
                mass: style.mass,
                linear_damping: style.damping.0,
                angular_damping: style.damping.1,
                friction: BODY_FRICTION,
                restitution: 0.0,
                group: SWING_GROUP,
                mask: (1 << BODY_GROUP) | (1 << FLOOR_GROUP),
                motion: PartMotion::Simulate,
                offset: Mat4::IDENTITY,
            });
            rig.joints.push(JointPart {
                bodies: (holder, part),
                position: head,
                rotation: Quat::from_rotation_arc(Vec3::Z, direction),
                linear: [Span::LOCKED; 3],
                angular: [
                    Span::around(style.swing),
                    Span::around(style.swing),
                    Span::around(style.twist),
                ],
                linear_spring: Vec3::ZERO,
                angular_spring: Vec3::splat(style.spring),
            });
            parts_of.insert(node, part);
        }
    }
    rig
}

fn add_anchor(rig: &mut RigidRig, node: Option<NodeId>, at: Vec3) -> usize {
    rig.parts.push(RigidPart {
        node,
        shape: PartShape::Sphere {
            radius: ANCHOR_RADIUS,
        },
        position: at,
        rotation: Quat::IDENTITY,
        mass: 0.0,
        linear_damping: 0.0,
        angular_damping: 0.0,
        friction: BODY_FRICTION,
        restitution: 0.0,
        group: BODY_GROUP,
        mask: 0,
        motion: PartMotion::Follow,
        offset: Mat4::IDENTITY,
    });
    rig.parts.len() - 1
}

fn add_body(
    rig: &mut RigidRig,
    anatomy: &Anatomy,
    vertices: &[RestVertex],
    position: impl Fn(NodeId) -> Vec3,
) {
    let skin_of = |bone: HumanBone, node: NodeId| -> Vec<Vec3> {
        let twists: Vec<NodeId> = anatomy
            .twists()
            .filter(|(twisted, _)| *twisted == bone)
            .map(|(_, twist)| twist)
            .collect();
        vertices
            .iter()
            .filter(|vertex| vertex.node == node || twists.contains(&vertex.node))
            .map(|vertex| vertex.position)
            .collect()
    };
    for (bone, next) in SEGMENTS {
        let Some(node) = anatomy.node(bone) else {
            continue;
        };
        let Some(end) = next.iter().find_map(|next| anatomy.node(*next)) else {
            continue;
        };
        let (start, end) = (position(node), position(end));
        let length = start.distance(end);
        if length < SHORTEST_SEGMENT {
            continue;
        }
        let distances: Vec<f32> = skin_of(bone, node)
            .into_iter()
            .map(|point| point.distance(nearest_on_segment(start, end, point)))
            .filter(|distance| *distance <= FARTHEST_SKIN)
            .collect();
        let Some(radius) = quantile(distances, BODY_QUANTILE) else {
            continue;
        };
        let direction = (end - start) / length;
        rig.parts.push(body_part(
            node,
            PartShape::Capsule {
                radius: radius.clamp(BODY_RADII.0, BODY_RADII.1),
                half_height: length * 0.5,
            },
            (start + end) * 0.5,
            Quat::from_rotation_arc(Vec3::Y, direction),
        ));
    }
    if let Some(head) = anatomy.node(HumanBone::Head) {
        let skin = skin_of(HumanBone::Head, head);
        if !skin.is_empty() {
            let center = skin.iter().copied().sum::<Vec3>() / skin.len() as f32;
            let distances = skin.iter().map(|point| point.distance(center)).collect();
            if let Some(radius) = quantile(distances, BODY_QUANTILE) {
                rig.parts.push(body_part(
                    head,
                    PartShape::Sphere {
                        radius: radius.clamp(BODY_RADII.0, BODY_RADII.1),
                    },
                    center,
                    Quat::IDENTITY,
                ));
            }
        }
    }
}

fn body_part(node: NodeId, shape: PartShape, position: Vec3, rotation: Quat) -> RigidPart {
    RigidPart {
        node: Some(node),
        shape,
        position,
        rotation,
        mass: 0.0,
        linear_damping: 0.0,
        angular_damping: 0.0,
        friction: BODY_FRICTION,
        restitution: 0.0,
        group: BODY_GROUP,
        mask: 1 << SWING_GROUP,
        motion: PartMotion::Follow,
        offset: Mat4::IDENTITY,
    }
}

fn quantile(mut values: Vec<f32>, at: f32) -> Option<f32> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let index = ((values.len() - 1) as f32 * at).round() as usize;
    values.get(index).copied()
}
