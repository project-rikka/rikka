use std::sync::Arc;

use animator_body::{HumanBone, HumanPose, LEFT_LEG, TORSO};
use animator_motion::{Goal, HumanMotion, MotionBake, Part, PartKey, PoseSample, Tag};
use rikka_model_core::glam::{Quat, Vec3};

use crate::support::BODY;

fn rest() -> HumanPose {
    *BODY.rest_pose()
}

fn eye(_: u32) -> Vec3 {
    Vec3::new(0.0, 1.5, 3.0)
}

fn keyed(
    part: Part,
    frame: u32,
    tag: Tag,
    pose: &HumanPose,
    edit: impl FnOnce(&mut PoseSample),
) -> PartKey {
    let mut pose_sample = PoseSample::resting(pose);
    edit(&mut pose_sample);
    PartKey {
        part,
        frame,
        tag,
        values: pose_sample.values(part),
        slopes: None,
    }
}

fn motion(keys: impl IntoIterator<Item = PartKey>) -> HumanMotion {
    let mut motion = HumanMotion::default();
    for key in keys {
        motion.insert(key);
    }
    motion
}

#[test]
fn pinned_foot_holds_through_span() {
    let scale = BODY.scale();
    let ankle = BODY.fk(&rest()).joint(HumanBone::LeftFoot);
    let goal = Goal {
        position: (ankle.position + Vec3::new(0.0, 0.05, 0.03)) / scale,
        rotation: ankle.rotation,
    };
    let leg = |frame: u32, pin: bool, bend: f32| {
        keyed(Part::LeftLeg, frame, Tag::Smooth, &rest(), |pose_sample| {
            pose_sample.pose.muscles[LEFT_LEG.start] = bend;
            pose_sample.pins[2].pin = pin;
            pose_sample.pins[2].goal = goal;
        })
    };
    let root = |frame: u32, shift: Vec3| {
        keyed(Part::Root, frame, Tag::Smooth, &rest(), |pose_sample| {
            pose_sample.pose.root_pos += shift / scale;
        })
    };
    let motion = motion([
        leg(0, true, 0.0),
        leg(30, true, 0.5),
        leg(45, false, 0.6),
        root(0, Vec3::ZERO),
        root(30, Vec3::new(0.06, -0.04, 0.05)),
    ]);
    let placed: Vec<Vec3> = (0..=45)
        .map(|frame| {
            let sample = motion.sample(frame as f32, BODY.rest_pose());
            let pose = sample.reached(&BODY, || eye(frame));
            BODY.fk(&pose).position(HumanBone::LeftFoot)
        })
        .collect();
    for (frame, at) in placed.iter().enumerate().take(31) {
        let off = at.distance(goal.position * scale);
        assert!(
            off < 5e-4,
            "the pinned ankle drifts {off} m at frame {frame}"
        );
    }
    assert!(
        placed[45].distance(goal.position * scale) > 0.01,
        "the foot lets go"
    );
}

fn dancing(torso: f32) -> HumanMotion {
    let mut keys = Vec::new();
    for (step, frame) in (0..=400).step_by(40).enumerate() {
        let swing = if step % 2 == 0 { 0.3 } else { -0.3 };
        keys.push(keyed(
            Part::Torso,
            frame,
            Tag::Smooth,
            &rest(),
            |pose_sample| {
                pose_sample.pose.muscles[TORSO.start + 2] = swing;
                if frame == 200 {
                    pose_sample.pose.muscles[TORSO.start] = torso;
                }
            },
        ));
        keys.push(keyed(
            Part::Root,
            frame,
            Tag::Ease,
            &rest(),
            |pose_sample| {
                pose_sample.pose.root_rot = Quat::from_rotation_y(swing);
            },
        ));
    }
    let mut motion = motion(keys);
    motion.settings.jiggle = 0.5;
    motion
}

fn same(one: &MotionBake, two: &MotionBake) {
    assert_eq!(one.frames(), two.frames());
    for (one, two) in poses(one).iter().zip(poses(two)) {
        for (a, b) in one.muscles.iter().zip(&two.muscles) {
            assert!((a - b).abs() < 1e-4, "{a} against {b}");
        }
        let apart = one.root_rot.inverse() * two.root_rot;
        let angle = 2.0 * apart.xyz().length().atan2(apart.w.abs());
        assert!(angle < 1e-4, "the root turns {angle} apart");
    }
}

fn poses(motion_bake: &MotionBake) -> Vec<HumanPose> {
    motion_bake.wait();
    (0..motion_bake.frames())
        .map(|frame| *motion_bake.baked_pose_at(frame).expect("a baked frame"))
        .collect()
}

#[test]
fn partial_rebake_matches_full_bake() {
    let body = Arc::clone(&BODY);
    let before = dancing(0.0);
    let after = dancing(0.6);
    let motion_bake = MotionBake::new(Arc::clone(&body), None, &before, eye);
    let baked = poses(&motion_bake);
    let dirty = after.dirty_since(&before).expect("the edit is seen");
    assert!(
        dirty.start > 0 && dirty.end < motion_bake.frames(),
        "{dirty:?}"
    );
    let rebaked = poses(&motion_bake.rebaked(&after, dirty.clone(), eye));
    same(
        &motion_bake.rebaked(&after, dirty.clone(), eye),
        &MotionBake::new(body, None, &after, eye),
    );
    assert_eq!(
        rebaked[..dirty.start as usize],
        baked[..dirty.start as usize]
    );
    assert_ne!(rebaked[200], baked[200]);
    assert_eq!(after.dirty_since(&after), None);
}
