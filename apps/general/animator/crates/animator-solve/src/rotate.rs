use animator_body::{Body, HumanBone, HumanPose, Worlds, rotation_vector, twist_about};
use rikka_model_core::glam::Quat;

use crate::effector::Pin;
use crate::floor::settle;
use crate::handle::Handle;
use crate::hold::{pinned, standing};
use crate::placing::Placing;
use crate::slack::Slack;

pub(crate) fn finish(
    body: &Body,
    pose: &HumanPose,
    moved: HumanPose,
    start: &Worlds,
    handle: Handle,
    pins: &[Pin],
    limits: bool,
) -> HumanPose {
    let mut all_pins = pinned(handle, pins);
    let slackened = Slack::new(body, &all_pins, limits).keep(body, pose, moved);
    all_pins.extend(standing(start, handle, &all_pins));
    settle(body, slackened, &all_pins, pose, limits)
}

#[must_use]
pub fn rotate(
    body: &Body,
    pose: &HumanPose,
    handle: Handle,
    turn: Quat,
    pins: &[Pin],
    limits: bool,
) -> HumanPose {
    Spin {
        handle,
        bones: &handle.turned(body),
        turn,
        roll: CarrierRoll::Passed,
    }
    .apply(body, pose, pins, limits)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CarrierRoll {
    Passed,
    Kept,
}

pub(crate) struct Spin<'a> {
    pub(crate) handle: Handle,
    pub(crate) bones: &'a [HumanBone],
    pub(crate) turn: Quat,
    pub(crate) roll: CarrierRoll,
}

impl Spin<'_> {
    pub(crate) fn apply(
        &self,
        body: &Body,
        pose: &HumanPose,
        pins: &[Pin],
        limits: bool,
    ) -> HumanPose {
        let handle = self.handle;
        let mut placing = Placing::new(body, *pose, pose, limits);
        let start = placing.before().clone();
        if let (CarrierRoll::Passed, Some(carrier)) = (self.roll, handle.carrier()) {
            let end = handle.pivot(body);
            if let Some(axis) = (start.position(end) - start.position(carrier)).try_normalize() {
                let roll = Quat::from_axis_angle(axis, twist_about(self.turn, axis));
                placing.place(carrier, roll * start.rotation(carrier));
            }
        }
        spread(&mut placing, &start, self.bones, self.turn);
        if handle.keeps_torso() {
            placing.place(HumanBone::Spine, start.rotation(HumanBone::Spine));
        }
        finish(body, pose, placing.finish(), &start, handle, pins, limits)
    }
}

fn spread(placing: &mut Placing<'_>, start: &Worlds, bones: &[HumanBone], turn: Quat) {
    let whole = rotation_vector(turn);
    for (at, bone) in bones.iter().enumerate() {
        let share = Quat::from_scaled_axis(whole * ((at + 1) as f32 / bones.len() as f32));
        placing.place(*bone, share * start.rotation(*bone));
    }
}
