use std::ops::Range;

use animator_body::{
    Body, Dof, EYES, HumanBone, HumanPose, Joint, Limb, MUSCLE_COUNT, Side, muscle_of, muscles,
    muscles_of,
};
use animator_solve::{parent_turn, reach, smoothstep};
use rikka_model_core::glam::{Quat, Vec3};

use crate::pace::hastes;
use crate::score::{Score, turn_in_world};
use crate::{FRAMES_PER_WORKER, PARALLEL};

const EASY_SHARE: f32 = 0.9;
const FOLDED_OVER: (f32, f32) = (2.1, 2.9);
const NOTICED: f32 = 0.09;
const MOST_SWIVELLED: f32 = 0.45;

const TIGHTER: [(HumanBone, Dof, f32, f32); 6] = [
    (HumanBone::LeftHand, Dof::Bend, -72.0, 68.0),
    (HumanBone::RightHand, Dof::Bend, -72.0, 68.0),
    (HumanBone::LeftHand, Dof::Side, -32.0, 32.0),
    (HumanBone::RightHand, Dof::Side, -32.0, 32.0),
    (HumanBone::LeftLowerLeg, Dof::Twist, -35.0, 35.0),
    (HumanBone::RightLowerLeg, Dof::Twist, -35.0, 35.0),
];

pub(crate) struct Ranges([(f32, f32); MUSCLE_COUNT]);

impl Ranges {
    pub(crate) fn new(body: &Body) -> Self {
        let rest = body.rest_pose();
        let mut ranges = std::array::from_fn(|index| muscles()[index].angles(true));
        for (bone, dof, low, high) in TIGHTER {
            if let Some(index) = muscle_of(bone, dof) {
                ranges[index] = (low.to_radians(), high.to_radians());
            }
        }
        for (index, range) in ranges.iter_mut().enumerate() {
            let resting = muscles()[index].angle(rest.muscles[index]);
            *range = (range.0.min(resting), range.1.max(resting));
        }
        Self(ranges)
    }

    fn relief(&self, index: usize, pose: &HumanPose) -> f32 {
        let angle = muscles()[index].angle(pose.muscles[index]);
        let (low, high) = self.0[index];
        let most = match angle >= 0.0 {
            true => high,
            false => -low,
        };
        let easy = most * EASY_SHARE;
        let over = angle.abs() - easy;
        if over <= 0.0 {
            return 0.0;
        }
        let room = most - easy;
        let kept = match room > f32::EPSILON {
            true => room * (over / room).tanh(),
            false => 0.0,
        };
        let holds = 1.0 - smoothstep(FOLDED_OVER, angle.abs());
        (kept - over) * holds * angle.signum()
    }

    fn ease(&self, indices: Range<usize>, pose: &mut HumanPose, strength: f32) -> bool {
        let mut eased = false;
        for index in indices {
            let relief = self.relief(index, pose);
            if relief != 0.0 {
                let muscle = &muscles()[index];
                let angle = muscle.angle(pose.muscles[index]);
                pose.muscles[index] = muscle.value(angle + relief * strength);
                eased = true;
            }
        }
        eased
    }

    fn is_strained(&self, pose: &HumanPose) -> bool {
        (0..MUSCLE_COUNT)
            .filter(|index| !EYES.contains(index))
            .any(|index| {
                let angle = muscles()[index].angle(pose.muscles[index]);
                let (low, high) = self.0[index];
                (low - angle).max(angle - high) > NOTICED
            })
    }
}

pub(crate) fn ease_joints(score: &mut Score<'_>, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let body = score.body;
    let ranges = Ranges::new(body);
    score.each(|_, pose| {
        let before = body.fk(pose);
        let mut moved = false;
        for bone in [
            HumanBone::Spine,
            HumanBone::Chest,
            HumanBone::UpperChest,
            HumanBone::Neck,
            HumanBone::Head,
        ] {
            moved |= ranges.ease(muscles_of(bone), pose, strength);
        }
        for side in Side::BOTH {
            let [upper, lower, hand] = side.arm().chain();
            let mut raised = moved;
            for bone in [side.shoulder(), upper] {
                raised |= ranges.ease(muscles_of(bone), pose, strength);
            }
            if raised {
                let goal = before.joint(hand);
                let turn = Some(goal.rotation);
                reach(body, pose, side.arm(), goal.position, turn, 1.0);
                if swivel(body, &ranges, pose, side.arm(), Twisted::Upper, strength) {
                    reach(body, pose, side.arm(), goal.position, turn, 1.0);
                }
            }
            if let Some(twist) = muscle_of(lower, Dof::Twist) {
                ranges.ease(twist..twist + 1, pose, strength);
            }
            ranges.ease(muscles_of(hand), pose, strength);
            ranges.ease(side.fingers(), pose, strength);
            ranges.ease(muscles_of(side.toes()), pose, strength);
        }
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Twisted {
    Upper,
    Lower,
}

fn swivel(
    body: &Body,
    ranges: &Ranges,
    pose: &mut HumanPose,
    limb: Limb,
    twisted: Twisted,
    strength: f32,
) -> bool {
    let [upper, lower, end] = limb.chain();
    let (bone, toward) = match twisted {
        Twisted::Upper => (upper, 1.0),
        Twisted::Lower => (lower, -1.0),
    };
    let Some((axis, index)) = body.axis(bone, Dof::Twist).zip(muscle_of(bone, Dof::Twist)) else {
        return false;
    };
    let relief = ranges.relief(index, pose);
    if relief == 0.0 {
        return false;
    }
    let worlds = body.fk(pose);
    let Some(along) = (worlds.position(end) - worlds.position(upper)).try_normalize() else {
        return false;
    };
    let facing: Vec3 = worlds.rotation(bone) * axis;
    let angle = (toward * relief * strength).clamp(-MOST_SWIVELLED, MOST_SWIVELLED);
    let by = Quat::from_axis_angle(along, angle * facing.dot(along));
    turn_in_world(body, &worlds, pose, upper, by);
    true
}

pub(crate) fn face_foot(
    body: &Body,
    ranges: &Ranges,
    pose: &mut HumanPose,
    leg: Limb,
    foot: Joint,
    strength: f32,
) {
    if strength <= 0.0 {
        return;
    }
    let [_, lower, end] = leg.chain();
    if let Some((side, twist)) = muscle_of(end, Dof::Side).zip(muscle_of(lower, Dof::Twist)) {
        let relief = ranges.relief(side, pose);
        if relief != 0.0 {
            let muscle = &muscles()[twist];
            let turned = muscle.angle(pose.muscles[twist]) - relief * strength;
            pose.muscles[twist] = muscle.value(turned);
            let shin = parent_turn(body, &body.fk(pose), end);
            body.set_local_rotation(end, (shin.inverse() * foot.rotation).normalize(), pose);
        }
    }
    if swivel(body, ranges, pose, leg, Twisted::Lower, strength) {
        reach(body, pose, leg, foot.position, Some(foot.rotation), 1.0);
    }
}

pub(crate) fn strained(body: &Body, poses: &[HumanPose]) -> f32 {
    let ranges = Ranges::new(body);
    let bent = PARALLEL
        .grain(FRAMES_PER_WORKER)
        .collect(poses.len(), |at| ranges.is_strained(&poses[at]));
    let strained = bent
        .iter()
        .zip(hastes(body, poses))
        .filter(|(bent, hasty)| **bent || *hasty)
        .count();
    strained as f32 / poses.len() as f32
}
