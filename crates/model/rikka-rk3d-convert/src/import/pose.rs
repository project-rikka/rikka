use std::collections::BTreeMap;

use glam::{Mat4, Quat, Vec3};
use rikka_model_core::{HumanBone, Side, Transform};
use rikka_rk3d::{BoneTransform, ElementRef, Key, Pose, PoseRole, RestPose};

use super::Reading;
use super::rig::Bones;

const T_ANGLE: f32 = 12.0;
const A_ANGLES: std::ops::RangeInclusive<f32> = 20.0..=65.0;
const A_POSE_ANGLE: f32 = 37.0;

const ARMS: [[HumanBone; 3]; 2] = [
    [
        HumanBone::LeftUpperArm,
        HumanBone::LeftLowerArm,
        HumanBone::LeftHand,
    ],
    [
        HumanBone::RightUpperArm,
        HumanBone::RightLowerArm,
        HumanBone::RightHand,
    ],
];

fn arm(bones: &Bones, arm: [HumanBone; 3]) -> Option<[usize; 3]> {
    let [Some(upper), Some(lower), Some(hand)] = arm.map(|bone| bones.find(bone)) else {
        return None;
    };
    Some([upper, lower, hand])
}

fn below_horizon(direction: Vec3) -> f32 {
    (-direction.y)
        .atan2(direction.x.hypot(direction.z))
        .to_degrees()
}

impl Reading<'_> {
    pub(super) fn read_poses(&mut self) {
        if let Some(pose) = self.bones.saved_pose() {
            let key = Key::new("original").expect("the name is a key");
            self.document.poses.insert(key, pose);
        }
        let arms: Vec<[usize; 3]> = ARMS
            .iter()
            .filter_map(|&held| arm(&self.bones, held))
            .collect();
        if arms.len() != ARMS.len() {
            return;
        }
        let angle = arms
            .iter()
            .map(|&[upper, _, hand]| {
                below_horizon(self.bones.position(hand) - self.bones.position(upper))
            })
            .sum::<f32>()
            / arms.len() as f32;
        let rest = match angle {
            angle if angle.abs() <= T_ANGLE => RestPose::T,
            angle if A_ANGLES.contains(&angle) => RestPose::A,
            _ => RestPose::Other,
        };
        self.document.body.skeleton.rest_pose = rest;
        for (role, wanted, degrees, key, name) in [
            (PoseRole::TPose, RestPose::T, 0.0, "t-pose", "T-pose"),
            (
                PoseRole::APose,
                RestPose::A,
                A_POSE_ANGLE,
                "a-pose",
                "A-pose",
            ),
        ] {
            if rest != wanted {
                let pose = Pose {
                    name: name.to_owned(),
                    role: Some(role),
                    bones: lowered(&self.bones, &arms, degrees),
                    ..Pose::default()
                };
                let key = Key::new(key).expect("the name is a key");
                self.document.poses.insert(key, pose);
            }
        }
    }
}

fn lowered(
    bones: &Bones,
    arms: &[[usize; 3]],
    degrees: f32,
) -> BTreeMap<ElementRef, BoneTransform> {
    let mut worlds: Vec<Mat4> = (0..bones.len()).map(|at| bones.rest(at)).collect();
    let mut moved: BTreeMap<ElementRef, BoneTransform> = BTreeMap::new();
    for &[upper, lower, hand] in arms {
        let side = match bones.human(upper).map(HumanBone::side) {
            Some(Side::Right) => -1.0,
            _ => 1.0,
        };
        let (sine, cosine) = degrees.to_radians().sin_cos();
        let wanted = Vec3::new(side * cosine, -sine, 0.0);
        for (start, end) in [(upper, lower), (lower, hand)] {
            let from = worlds[start].w_axis.truncate();
            let to = worlds[end].w_axis.truncate();
            let Some(direction) = (to - from).try_normalize() else {
                continue;
            };
            let turn = Quat::from_rotation_arc(direction, wanted);
            let about = Mat4::from_translation(from)
                * Mat4::from_quat(turn)
                * Mat4::from_translation(-from);
            for (at, world) in worlds.iter_mut().enumerate() {
                let hangs = std::iter::successors(Some(at), |&bone| bones.parent(bone))
                    .any(|bone| bone == start);
                if hangs {
                    *world = about * *world;
                }
            }
            let above = bones
                .parent(start)
                .map_or(Mat4::IDENTITY, |parent| worlds[parent]);
            let local = Transform::from_matrix(above.inverse() * worlds[start]);
            moved.insert(
                bones.place(start),
                BoneTransform {
                    translation: local.translation,
                    rotation: local.rotation,
                    scale: Vec3::ONE,
                },
            );
        }
    }
    moved
}
