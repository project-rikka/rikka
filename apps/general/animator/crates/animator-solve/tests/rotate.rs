use animator_body::{Body, Dof, HumanBone, Side, muscle_of};
use animator_solve::{Handle, rotate};
use rikka_model_core::glam::{Quat, Vec3};

use crate::support::{BODY, feet_stay, rest};
#[test]
fn rotating_centre_keeps_feet_planted() {
    let body: &Body = &BODY;
    let pose = rest();
    let result = rotate(
        body,
        &pose,
        Handle::Centre,
        Quat::from_rotation_y(0.3),
        &[],
        true,
    );
    feet_stay(body, &pose, &result, "Centre turned");
    assert!(result.root_rot.angle_between(pose.root_rot) > 0.25);
}

#[test]
fn rotation_stops_at_joint_limit() {
    let body: &Body = &BODY;
    let pose = rest();
    let worlds = body.fk(&pose);
    let lower = HumanBone::LeftLowerArm;
    let bend =
        worlds.rotation(HumanBone::LeftUpperArm) * body.axis(lower, Dof::Bend).expect("an elbow");
    let result = rotate(
        body,
        &pose,
        Handle::Forearm(Side::Left),
        Quat::from_axis_angle(bend, 3.0),
        &[],
        true,
    );
    assert!(
        result
            .muscles
            .iter()
            .all(|muscle| muscle.abs() <= 1.0 + 1e-6)
    );
    let index = muscle_of(lower, Dof::Bend).expect("an elbow");
    assert!(result.muscles[index] > 0.9, "{}", result.muscles[index]);
    assert!(Vec3::ZERO.distance(result.root_pos - pose.root_pos) < 1e-6);
}
