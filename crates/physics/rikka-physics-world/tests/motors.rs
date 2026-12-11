use rikka_physics_world::{
    Axis, AxisMotor, Body, BodyId, Cuboid, D6, JointId, Material, Motion, Plane, ShapeDef,
    Transform, Vec3, World,
};

const DT: f64 = 1.0 / 120.0;

fn rig() -> (World, JointId, BodyId) {
    let mut world = World::builder().build().unwrap();
    world.create_body(Body::fixed().shape(Plane::up())).unwrap();
    let anchor = world
        .create_body(
            Body::kinematic()
                .position(Vec3::new(0.0, 1.5, 0.0))
                .shape(Cuboid::new(Vec3::splat(0.05))),
        )
        .unwrap();
    let swing = world
        .create_body(
            Body::dynamic()
                .position(Vec3::new(0.0, 1.2, 0.0))
                .shape(Cuboid::new(Vec3::new(0.05, 0.15, 0.05)))
                .mass(0.2),
        )
        .unwrap();
    let mut joint = D6::new(anchor, swing).local_frames(
        Transform::from_translation(Vec3::new(0.0, -0.15, 0.0)),
        Transform::from_translation(Vec3::new(0.0, 0.15, 0.0)),
    );
    for axis in Axis::LINEAR {
        joint = joint.motion(
            axis,
            Motion::Limited {
                lower: -0.05,
                upper: 0.05,
            },
        );
    }
    for axis in Axis::ANGULAR {
        joint = joint.motion(axis, Motion::Free);
    }
    let joint = world.create_joint(joint).unwrap();
    (world, joint, swing)
}

fn motors(tick: u32) -> [AxisMotor; 6] {
    Axis::ALL.map(|axis| {
        let phase = tick as f32 * 0.05 + axis as u32 as f32;
        AxisMotor {
            axis,
            velocity: phase.sin(),
            max_effort: 0.5 + 0.25 * phase.cos(),
        }
    })
}

#[test]
fn batched_motors_match_single_axis_motors() {
    let (mut batched, joint, _) = rig();
    let (mut single, _, _) = rig();
    for tick in 0..240 {
        let motors = motors(tick);
        batched.set_joint_motors(joint, &motors).unwrap();
        for motor in motors {
            single
                .set_joint_motor(joint, motor.axis, motor.velocity, motor.max_effort)
                .unwrap();
        }
        batched.advance(DT);
        single.advance(DT);
        assert_eq!(batched.state_hash(), single.state_hash(), "tick {tick}");
    }
    let motor = AxisMotor {
        axis: Axis::Twist,
        velocity: f32::NAN,
        max_effort: 1.0,
    };
    assert!(batched.set_joint_motors(joint, &[motor]).is_err());
}

#[test]
fn rebuilds_restore_the_last_of_repeated_settings() {
    let (mut edited, _, swing) = rig();
    let shape = edited
        .create_shape(swing, ShapeDef::new(Cuboid::new(Vec3::splat(0.02))))
        .unwrap();
    for step in 0..50 {
        let scale = step as f32 / 50.0;
        edited
            .set_gravity(Vec3::new(scale, -9.81 * scale, 0.0))
            .unwrap();
        edited
            .set_material(shape, Material::default().friction(scale))
            .unwrap();
        edited.advance(DT);
    }
    let gravity = edited.gravity();
    edited.reset().unwrap();
    assert_eq!(edited.gravity(), gravity);

    let (mut fresh, _, swing) = rig();
    let shape = fresh
        .create_shape(swing, ShapeDef::new(Cuboid::new(Vec3::splat(0.02))))
        .unwrap();
    fresh.set_gravity(gravity).unwrap();
    fresh
        .set_material(shape, Material::default().friction(49.0 / 50.0))
        .unwrap();
    for tick in 0..120 {
        edited.advance(DT);
        fresh.advance(DT);
        assert_eq!(edited.state_hash(), fresh.state_hash(), "tick {tick}");
    }
}
