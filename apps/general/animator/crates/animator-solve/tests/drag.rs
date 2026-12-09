use std::sync::Arc;

use animator_body::{Dof, HumanBone, HumanPose, Side, muscle_of, muscles};
use animator_solve::{DragScope, DragSession, Handle};
use rikka_model_core::glam::Vec3;

use crate::support::BODY;

fn within_limits(pose: &HumanPose, limits: bool) -> bool {
    pose.muscles.iter().zip(muscles()).all(|(value, muscle)| {
        let (low, high) = muscle.bounds(limits);
        (low - 1e-6..=high + 1e-6).contains(value)
    })
}

#[test]
fn hand_drag_keeps_elbow_outside_body() {
    const STEPS: usize = 40;
    let body = Arc::clone(&BODY);
    let pose = *body.rest_pose();
    let worlds = body.fk(&pose);
    let scale = body.scale();
    let hips = worlds.position(HumanBone::Hips);
    let head = worlds.position(HumanBone::Head);
    let shoulder = worlds.position(HumanBone::LeftUpperArm);
    let other = worlds.position(HumanBone::RightUpperArm);
    let handle = Handle::Hand(Side::Left);
    let start = handle.point(&body, &worlds);
    for (name, target) in [
        (
            "down at the side",
            shoulder + Vec3::new(0.03, -0.4, 0.0) * scale,
        ),
        ("before the belly", hips + Vec3::new(0.0, 0.2, 0.2) * scale),
        (
            "before the chest",
            other + Vec3::new(0.0, -0.05, 0.2) * scale,
        ),
        ("at the cheek", head + Vec3::new(0.06, -0.03, 0.14) * scale),
        ("on the hip", hips + Vec3::new(0.18, 0.05, 0.0) * scale),
        ("raised high", shoulder + Vec3::new(0.1, 0.36, 0.1) * scale),
    ] {
        let mut session = DragSession::begin(Arc::clone(&body), pose, handle, &[], true);
        let mut elbow = worlds.position(HumanBone::LeftLowerArm);
        let mut current = pose;
        for step in 1..=STEPS {
            current = session.update(
                (target - start) * (step as f32 / STEPS as f32),
                DragScope::Limb,
            );
            let now = body.fk(&current).position(HumanBone::LeftLowerArm);
            let leap = now.distance(elbow) / (start.distance(target) / STEPS as f32);
            assert!(leap < 10.0, "{name}: the elbow leaps {leap} hand steps");
            elbow = now;
        }
        let after = body.fk(&current);
        let miss = handle.point(&body, &after).distance(target);
        assert!(miss < 0.002 * scale, "{name}: the hand stays {miss} short");
        assert!(within_limits(&current, true), "{name}");
        assert!(
            !body.bulk().holds(&after, elbow, 0.0),
            "{name}: the elbow sinks into the body"
        );
    }
}

#[test]
fn leg_markers_raise_the_thigh_and_bend_the_knee() {
    const STEPS: usize = 10;
    let body = Arc::clone(&BODY);
    let pose = *body.rest_pose();
    let scale = body.scale();
    let other = body.fk(&pose).position(HumanBone::RightFoot);
    for (handle, travel, bone) in [
        (
            Handle::Thigh(Side::Left),
            Vec3::new(0.0, 0.1, 0.25),
            HumanBone::LeftUpperLeg,
        ),
        (
            Handle::Shin(Side::Left),
            Vec3::new(0.0, 0.0, -0.2),
            HumanBone::LeftLowerLeg,
        ),
    ] {
        let mut session = DragSession::begin(Arc::clone(&body), pose, handle, &[], true);
        let mut current = pose;
        for step in 1..=STEPS {
            current = session.update(
                travel * scale * (step as f32 / STEPS as f32),
                DragScope::Limb,
            );
        }
        let bend = muscle_of(bone, Dof::Bend).expect("a leg bend");
        let raised = current.muscles[bend] - pose.muscles[bend];
        assert!(raised > 0.1, "{handle:?} bends {bone:?} by {raised}");
        let slid = body
            .fk(&current)
            .position(HumanBone::RightFoot)
            .distance(other);
        assert!(
            slid < 0.002 * scale,
            "{handle:?}: the standing foot slid {slid}"
        );
    }
}

#[test]
fn drags_respect_muscle_limits() {
    let body = Arc::clone(&BODY);
    let pose = *body.rest_pose();
    for handle in Handle::ALL {
        for limits in [true, false] {
            for travel in [Vec3::new(-0.6, 0.9, -0.8), Vec3::new(0.7, -0.5, 0.9)] {
                let mut session = DragSession::begin(Arc::clone(&body), pose, handle, &[], limits);
                for step in 1..=6 {
                    let result = session.update(travel * (step as f32 / 6.0), DragScope::FullBody);
                    assert!(
                        within_limits(&result, limits),
                        "{handle:?} keeps limits {limits}"
                    );
                }
            }
        }
    }
}
