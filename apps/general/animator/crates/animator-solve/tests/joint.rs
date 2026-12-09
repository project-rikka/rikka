use animator_body::{Body, Dof, HumanBone, HumanPose, Side};
use animator_solve::{Handle, JointAxis, mirror_joint, reset_joint};
use rikka_model_core::glam::{Quat, Vec3};

use crate::support::{BODY, feet_stay, rest};

const NEAR: f32 = 1e-3;
const STEP: f32 = 0.2;
const LIFT: f32 = 0.5;

fn aloft() -> HumanPose {
    let mut pose = rest();
    pose.root_pos += Vec3::Y * LIFT;
    pose
}

fn axes(body: &Body) -> Vec<JointAxis> {
    Handle::ALL
        .into_iter()
        .filter(|handle| handle.fits(body))
        .flat_map(|handle| handle.axes(body))
        .collect()
}

#[test]
fn joints_offer_their_anatomical_axes() {
    let body: &Body = &BODY;
    let side = Side::Left;
    let all = vec![Dof::Bend, Dof::Side, Dof::Twist];
    let toes = match body.has(side.toes()) {
        true => vec![Dof::Bend],
        false => Vec::new(),
    };
    for (handle, expected) in [
        (Handle::Centre, all.clone()),
        (Handle::LowerBody, all.clone()),
        (Handle::UpperBody, all.clone()),
        (Handle::Head, all.clone()),
        (Handle::Shoulder(side), vec![Dof::Bend, Dof::Side]),
        (Handle::UpperArm(side), all.clone()),
        (Handle::Forearm(side), vec![Dof::Bend, Dof::Twist]),
        (Handle::Hand(side), all.clone()),
        (Handle::Thigh(side), all.clone()),
        (Handle::Shin(side), vec![Dof::Bend, Dof::Twist]),
        (Handle::Foot(side), vec![Dof::Bend, Dof::Side]),
        (Handle::Toes(side), toes),
    ] {
        let offered: Vec<Dof> = handle.axes(body).iter().map(JointAxis::dof).collect();
        assert_eq!(offered, expected, "{handle:?}");
    }
}

#[test]
fn setting_an_axis_reads_back_the_angle() {
    let body: &Body = &BODY;
    let pose = aloft();
    for axis in axes(body) {
        let (low, high) = axis.extent(body, &pose, true);
        let now = axis.angle(body, &pose);
        for target in [now + (high - now) * 0.5, now + (low - now) * 0.5] {
            let result = axis.set(body, &pose, target, &[], true);
            let read = axis.angle(body, &result);
            assert!(
                (read - target).abs() < NEAR,
                "{axis:?} reads {read} after setting {target}"
            );
        }
    }
}

#[test]
fn setting_past_a_limit_stops_there() {
    let body: &Body = &BODY;
    let pose = aloft();
    for axis in axes(body) {
        let Some((low, high)) = axis.range(body, &pose, true) else {
            continue;
        };
        for (target, limit) in [(high + 1.0, high), (low - 1.0, low)] {
            let read = axis.angle(body, &axis.set(body, &pose, target, &[], true));
            assert!(
                (read - limit).abs() < NEAR,
                "{axis:?} reads {read} beyond its limit {limit}"
            );
        }
    }
}

#[test]
fn turning_an_axis_rotates_about_its_direction() {
    let body: &Body = &BODY;
    let pose = aloft();
    let worlds = body.fk(&pose);
    for axis in axes(body) {
        let handle = axis.handle();
        if matches!(handle, Handle::UpperBody | Handle::Head) {
            continue;
        }
        let direction = axis.direction(body, &worlds).expect("an axis direction");
        let (_, high) = axis.extent(body, &pose, true);
        let by = match high - axis.angle(body, &pose) > STEP * 1.5 {
            true => STEP,
            false => -STEP,
        };
        let result = axis.turn(body, &pose, by, &[], true);
        let after = body.fk(&result);
        let turn = Quat::from_axis_angle(direction, by);
        match handle {
            Handle::Centre | Handle::LowerBody => {
                let off = after
                    .rotation(HumanBone::Hips)
                    .angle_between(turn * worlds.rotation(HumanBone::Hips));
                assert!(off < NEAR, "{axis:?} turns the hips {off} rad astray");
            }
            _ => {
                let centre = worlds.position(handle.joint(body));
                let expected = centre + turn * (handle.point(body, &worlds) - centre);
                let off = handle.point(body, &after).distance(expected);
                assert!(
                    off < NEAR * body.scale(),
                    "{axis:?} carries its marker {off} astray"
                );
            }
        }
    }
}

#[test]
fn turning_the_body_keeps_planted_feet() {
    let body: &Body = &BODY;
    let pose = rest();
    for handle in [Handle::Centre, Handle::LowerBody] {
        let axis = handle.axis(body, Dof::Twist).expect("the body turns");
        let result = axis.turn(body, &pose, STEP, &[], true);
        feet_stay(body, &pose, &result, &format!("{handle:?}"));
        let turned = (axis.angle(body, &result) - axis.angle(body, &pose)).abs();
        assert!(
            (turned - STEP).abs() < NEAR,
            "{handle:?} turns {turned} rad"
        );
    }
}

#[test]
fn mirroring_copies_a_joint_to_the_other_side() {
    let body: &Body = &BODY;
    let side = Side::Left;
    for handle in [
        Handle::Shoulder(side),
        Handle::UpperArm(side),
        Handle::Forearm(side),
        Handle::Hand(side),
        Handle::Thigh(side),
        Handle::Shin(side),
        Handle::Foot(side),
    ] {
        let mut pose = aloft();
        for axis in handle.axes(body) {
            let (low, high) = axis.extent(body, &pose, true);
            pose = axis.set(body, &pose, low * 0.3 + high * 0.7, &[], true);
        }
        let mirrored = mirror_joint(body, &pose, handle, &[], true);
        for axis in handle.axes(body) {
            let opposite = handle
                .mirrored()
                .axis(body, axis.dof())
                .expect("the other side has the same axis");
            let (one, two) = (axis.angle(body, &mirrored), opposite.angle(body, &mirrored));
            assert!((one - two).abs() < NEAR, "{axis:?}: {one} mirrors as {two}");
        }
    }
}

#[test]
fn resetting_a_joint_returns_it_to_rest() {
    let body: &Body = &BODY;
    let rest_pose = aloft();
    for axis in axes(body) {
        let (low, high) = axis.extent(body, &rest_pose, true);
        let posed = axis.set(body, &rest_pose, low * 0.4 + high * 0.6, &[], true);
        let reset = reset_joint(body, &posed, axis.handle(), &[], true);
        let (read, rested) = (axis.angle(body, &reset), axis.angle(body, &rest_pose));
        assert!(
            (read - rested).abs() < NEAR,
            "{axis:?} resets to {read} instead of {rested}"
        );
    }
}
