use animator_body::{Body, HumanBone, HumanPose, Side, Worlds};
use animator_solve::parent_turn;
use rikka_model_core::glam::{Quat, Vec3};

use crate::series::aligned;
use crate::{FRAMES_PER_WORKER, PARALLEL};

#[derive(Clone, Debug)]
pub(crate) struct Path {
    pub(crate) points: Vec<Vec3>,
    pub(crate) turns: Vec<Quat>,
}

pub(crate) struct Score<'a> {
    pub(crate) body: &'a Body,
    pub(crate) poses: Vec<HumanPose>,
    pub(crate) feet: [Path; 2],
}

impl<'a> Score<'a> {
    pub(crate) fn new(body: &'a Body, poses: Vec<HumanPose>) -> Self {
        let worlds = worlds_of(body, &poses);
        let feet = Side::BOTH.map(|side| {
            let ankles = worlds.iter().map(|worlds| worlds.joint(side.foot()));
            let (points, turns): (Vec<Vec3>, Vec<Quat>) = ankles
                .map(|ankle| (ankle.position / body.scale(), ankle.rotation))
                .unzip();
            Path {
                points,
                turns: aligned(&turns),
            }
        });
        Self { body, poses, feet }
    }

    pub(crate) fn len(&self) -> usize {
        self.poses.len()
    }

    pub(crate) fn worlds(&self) -> Vec<Worlds> {
        worlds_of(self.body, &self.poses)
    }

    pub(crate) fn each(&mut self, work: impl Fn(usize, &mut HumanPose) + Sync) {
        PARALLEL
            .grain(FRAMES_PER_WORKER)
            .fill(&mut self.poses, work);
    }
}

pub(crate) fn worlds_of(body: &Body, poses: &[HumanPose]) -> Vec<Worlds> {
    PARALLEL
        .grain(FRAMES_PER_WORKER)
        .collect(poses.len(), |at| body.fk(&poses[at]))
}

pub(crate) fn joint_bones(body: &Body) -> impl Iterator<Item = HumanBone> {
    HumanBone::ALL.iter().copied().filter(|bone| {
        body.has(*bone)
            && !matches!(
                bone,
                HumanBone::LeftEye | HumanBone::RightEye | HumanBone::Jaw
            )
    })
}

pub(crate) fn upper_bones(body: &Body) -> Vec<HumanBone> {
    joint_bones(body)
        .filter(|bone| *bone != HumanBone::Hips && !is_below_the_hips(*bone))
        .collect()
}

pub(crate) fn body_bones(body: &Body) -> Vec<HumanBone> {
    let mut bones = upper_bones(body);
    bones.push(HumanBone::Hips);
    bones
}

fn is_below_the_hips(bone: HumanBone) -> bool {
    Side::BOTH.into_iter().any(|side| {
        let leg = side.leg().chain();
        leg.contains(&bone) || bone == side.toes()
    })
}

pub(crate) fn turns_of(body: &Body, poses: &[HumanPose], bone: HumanBone) -> Vec<Quat> {
    let turns: Vec<Quat> = poses
        .iter()
        .map(|pose| body.local_rotation(bone, pose))
        .collect();
    aligned(&turns)
}

pub(crate) fn roots_of(poses: &[HumanPose]) -> Vec<Vec3> {
    poses.iter().map(|pose| pose.root_pos).collect()
}

pub(crate) fn reworked(
    body: &Body,
    poses: &mut [HumanPose],
    bones: &[HumanBone],
    work: impl Fn(&[HumanPose], HumanBone, Vec<Quat>) -> Option<Vec<Quat>> + Sync,
) {
    let changed = {
        let poses = &*poses;
        PARALLEL.map(bones, |bone| {
            work(poses, *bone, turns_of(body, poses, *bone))
        })
    };
    PARALLEL.grain(FRAMES_PER_WORKER).fill(poses, |at, pose| {
        for (bone, turns) in bones.iter().zip(&changed) {
            if let Some(turns) = turns {
                body.set_local_rotation(*bone, turns[at], pose);
            }
        }
    });
}

pub(crate) fn turn_in_world(
    body: &Body,
    worlds: &Worlds,
    pose: &mut HumanPose,
    bone: HumanBone,
    by: Quat,
) {
    if !body.has(bone) {
        return;
    }
    let above = parent_turn(body, worlds, bone);
    let local = above.inverse() * by * above * body.local_rotation(bone, pose);
    body.set_local_rotation(bone, local.normalize(), pose);
}
