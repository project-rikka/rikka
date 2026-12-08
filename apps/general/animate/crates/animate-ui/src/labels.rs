use std::error::Error;

use animate_body::{Dof, Side};
use animate_fluid::EmitterSetting;
use animate_motion::Part;
use animate_prop::PropSetting;
use animate_solve::Handle;
use animate_sound::SoundSetting;
use animate_wind::WindSetting;
use rikka_i18n::{Label, tr};
use rikka_model::mmd::FRAMES_PER_SECOND;

pub fn frame_clock(frames: u32) -> String {
    let per_second = FRAMES_PER_SECOND as u32;
    let seconds = frames / per_second;
    format!(
        "{}:{:02}:{:02}",
        seconds / 60,
        seconds % 60,
        frames % per_second
    )
}

pub fn error_chain(error: &dyn Error) -> String {
    let mut parts = vec![error.to_string()];
    let mut source = error.source();
    while let Some(cause) = source {
        parts.push(cause.to_string());
        source = cause.source();
    }
    parts.join(": ")
}

pub fn part_label(part: Part) -> Label {
    match part {
        Part::Root => tr!("animate.part.root"),
        Part::Torso => tr!("animate.part.torso"),
        Part::Head => tr!("animate.part.head"),
        Part::LeftArm => tr!("animate.part.left_arm"),
        Part::RightArm => tr!("animate.part.right_arm"),
        Part::LeftFingers => tr!("animate.part.left_fingers"),
        Part::RightFingers => tr!("animate.part.right_fingers"),
        Part::LeftLeg => tr!("animate.part.left_leg"),
        Part::RightLeg => tr!("animate.part.right_leg"),
        Part::Gaze => tr!("animate.part.gaze"),
    }
}

pub fn sided_label(side: Side, part: Label) -> Label {
    tr!(
        "animate.marker.sided",
        side = side_label(side).as_str(),
        part = part.as_str()
    )
}

pub fn handle_label(handle: Handle) -> Label {
    let (side, part) = match handle {
        Handle::Centre => return tr!("animate.marker.centre"),
        Handle::LowerBody => return tr!("animate.marker.lower_body"),
        Handle::UpperBody => return tr!("animate.marker.upper_body"),
        Handle::Head => return tr!("animate.marker.head"),
        Handle::Shoulder(side) => (side, tr!("animate.marker.shoulder")),
        Handle::UpperArm(side) => (side, tr!("animate.marker.upper_arm")),
        Handle::Forearm(side) => (side, tr!("animate.marker.elbow")),
        Handle::Hand(side) => (side, tr!("animate.marker.hand")),
        Handle::Thigh(side) => (side, tr!("animate.marker.thigh")),
        Handle::Shin(side) => (side, tr!("animate.marker.knee")),
        Handle::Foot(side) => (side, tr!("animate.marker.foot")),
        Handle::Toes(side) => (side, tr!("animate.marker.toes")),
    };
    sided_label(side, part)
}

pub fn joint_axis_label(handle: Handle, dof: Dof) -> Label {
    match (handle, dof) {
        (Handle::Centre | Handle::LowerBody, Dof::Twist) => tr!("animate.joint.turn"),
        (Handle::Centre | Handle::LowerBody, Dof::Bend) => tr!("animate.joint.lean"),
        (Handle::Centre | Handle::LowerBody, Dof::Side) => tr!("animate.joint.tilt"),
        (_, Dof::Twist) => tr!("animate.joint.twist"),
        (Handle::Forearm(_) | Handle::Shin(_) | Handle::Toes(_), _) => tr!("animate.joint.bend"),
        (
            Handle::Shoulder(_) | Handle::UpperArm(_) | Handle::Hand(_) | Handle::Foot(_),
            Dof::Bend,
        ) => {
            tr!("animate.joint.up_down")
        }
        (Handle::Hand(_) | Handle::Foot(_), Dof::Side) => tr!("animate.joint.in_out"),
        (Handle::Thigh(_), Dof::Side) => tr!("animate.joint.open_close"),
        (Handle::UpperBody | Handle::Head, Dof::Side) => tr!("animate.joint.left_right"),
        (Handle::UpperBody | Handle::Head | Handle::Thigh(_), Dof::Bend)
        | (Handle::Shoulder(_) | Handle::UpperArm(_), Dof::Side) => {
            tr!("animate.joint.forward_back")
        }
    }
}

pub fn degrees(angle: f32) -> String {
    let rounded = angle.to_degrees().round() + 0.0;
    format!("{rounded}°")
}

pub fn emitter_setting_label(setting: EmitterSetting) -> Label {
    tr!(&format!("animate.liquid.setting.{}", setting.id()))
}

pub fn wind_setting_label(setting: WindSetting) -> Label {
    tr!(&format!("animate.wind.setting.{}", setting.id()))
}

pub fn prop_setting_label(setting: PropSetting) -> Label {
    tr!(&format!("animate.prop.setting.{}", setting.id()))
}

pub fn sound_setting_label(setting: SoundSetting) -> Label {
    tr!(&format!("animate.sound.setting.{}", setting.id()))
}

pub fn anchor_label() -> Label {
    tr!("animate.prop.anchor")
}

pub fn holding_hand_label(side: Side) -> Label {
    match side {
        Side::Left => tr!("animate.hold.left_hand"),
        Side::Right => tr!("animate.hold.right_hand"),
    }
}

pub fn side_label(side: Side) -> Label {
    match side {
        Side::Left => tr!("animate.hand.left"),
        Side::Right => tr!("animate.hand.right"),
    }
}

pub fn finger_label(finger: usize) -> Label {
    match finger {
        0 => tr!("animate.hand.thumb"),
        1 => tr!("animate.hand.index"),
        2 => tr!("animate.hand.middle"),
        3 => tr!("animate.hand.ring"),
        _ => tr!("animate.hand.little"),
    }
}
