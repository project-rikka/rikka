use std::sync::Arc;

use rikka_mmd::{Pmx, PmxBone, PmxJoint, PmxLimits, PmxPhysics, PmxRigidBody, PmxShape};
use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{Model, ModelBuilder, NodeId, Transform};

use crate::support::{Run, node};

const ANCHOR: Vec3 = Vec3::new(0.0, 1.0, 0.0);
const DROP: Vec3 = Vec3::new(0.0, -0.1, 0.0);
const FREE: PmxLimits = PmxLimits {
    lower: Vec3::splat(1.0),
    upper: Vec3::splat(-1.0),
};
const TURN: f32 = 0.3;
const SHIFT: f32 = 0.05;
const STIFFNESS: f32 = 50.0;
const DAMPING: f32 = 0.5;
const TICKS: usize = 240;

#[derive(Clone, Copy, Debug)]
enum Sprung {
    Shift(usize),
    Turn(usize),
}

fn pendulum(sprung: Sprung) -> (Arc<Model>, NodeId, NodeId) {
    let mut builder = ModelBuilder::new();
    let anchor = builder.add_node(node("anchor", None, ANCHOR));
    let bob = builder.add_node(node("bob", Some(anchor), DROP));
    let mut model = builder.finish().expect("a pendulum is a model");
    let bone = |name: &str, node, position, parent| PmxBone {
        name: name.to_owned(),
        node,
        position,
        parent,
        ..PmxBone::default()
    };
    let body = |bone, position, physics| PmxRigidBody {
        name: String::new(),
        english_name: String::new(),
        bone: Some(bone),
        group: 0,
        collision_mask: 0,
        shape: PmxShape::Sphere,
        size: Vec3::splat(0.02),
        position,
        rotation: Quat::IDENTITY,
        mass: 1.0,
        linear_damping: DAMPING,
        angular_damping: DAMPING,
        restitution: 0.0,
        friction: 0.0,
        physics,
    };
    let axis = |limits: &mut PmxLimits, spring: &mut Vec3, index: usize| {
        limits.lower[index] = FREE.lower[index];
        limits.upper[index] = FREE.upper[index];
        spring[index] = STIFFNESS;
    };
    let mut translation_limits = PmxLimits::default();
    let mut rotation_limits = PmxLimits::default();
    let mut translation_spring = Vec3::ZERO;
    let mut rotation_spring = Vec3::ZERO;
    match sprung {
        Sprung::Shift(index) => axis(&mut translation_limits, &mut translation_spring, index),
        Sprung::Turn(index) => axis(&mut rotation_limits, &mut rotation_spring, index),
    }
    model.extensions.insert(Pmx {
        root: anchor,
        bones: vec![
            bone("anchor", anchor, ANCHOR, None),
            bone("bob", bob, ANCHOR + DROP, Some(0)),
        ],
        rigid_bodies: vec![
            body(0, ANCHOR, PmxPhysics::Static),
            body(1, ANCHOR + DROP, PmxPhysics::Dynamic),
        ],
        joints: vec![PmxJoint {
            name: String::new(),
            english_name: String::new(),
            kind: 0,
            bodies: (Some(0), Some(1)),
            position: ANCHOR + DROP,
            rotation: Quat::IDENTITY,
            translation_limits,
            rotation_limits,
            translation_spring,
            rotation_spring,
        }],
        ..Pmx::default()
    });
    (Arc::new(model), anchor, bob)
}

fn offset(run: &Run, anchor: NodeId, bob: NodeId) -> (Vec3, f32) {
    let relative = run.instance.world(anchor).inverse() * run.instance.world(bob);
    let (_, rotation, translation) = relative.to_scale_rotation_translation();
    (translation - DROP, rotation.angle_between(Quat::IDENTITY))
}

#[test]
fn sprung_axes_pull_their_body_back_toward_its_rest_offset() {
    let cases = [
        Sprung::Shift(0),
        Sprung::Shift(1),
        Sprung::Shift(2),
        Sprung::Turn(0),
        Sprung::Turn(1),
        Sprung::Turn(2),
    ];
    let mut stuck = Vec::new();
    for sprung in cases {
        let (model, anchor, bob) = pendulum(sprung);
        let mut run = Run::new(model);
        run.gravity = Vec3::ZERO;
        let moved = match sprung {
            Sprung::Shift(index) => Transform::from_translation(
                ANCHOR
                    + Vec3::from_array(std::array::from_fn(|axis| match axis == index {
                        true => SHIFT,
                        false => 0.0,
                    })),
            ),
            Sprung::Turn(index) => Transform {
                rotation: Quat::from_axis_angle(
                    Vec3::from_array(std::array::from_fn(|axis| match axis == index {
                        true => 1.0,
                        false => 0.0,
                    })),
                    TURN,
                ),
                ..Transform::from_translation(ANCHOR)
            },
        };
        run.instance.pose_mut().set_local(anchor, moved);
        run.step(&[]);
        let (shift, turn) = offset(&run, anchor, bob);
        let first = shift.length().max(turn);
        run.steps(TICKS);
        let (shift, turn) = offset(&run, anchor, bob);
        let last = shift.length().max(turn);
        if first < 0.5 * SHIFT.min(TURN) || last > 0.5 * first {
            stuck.push(format!("{sprung:?} from {first} to {last}"));
        }
    }
    assert!(stuck.is_empty(), "{stuck:?}");
}
