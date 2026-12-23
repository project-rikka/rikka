use std::error::Error;

use animator_body::{Dof, Side};
use animator_fluid::EmitterSetting;
use animator_motion::Part;
use animator_prop::PropSetting;
use animator_solve::Handle;
use animator_sound::SoundSetting;
use animator_wind::WindSetting;
use rikka_i18n::{Label, tr};
use rikka_model::PartSlot;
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
        Part::Root => tr!("animator.part.root"),
        Part::Torso => tr!("animator.part.torso"),
        Part::Head => tr!("animator.part.head"),
        Part::LeftArm => tr!("animator.part.left_arm"),
        Part::RightArm => tr!("animator.part.right_arm"),
        Part::LeftFingers => tr!("animator.part.left_fingers"),
        Part::RightFingers => tr!("animator.part.right_fingers"),
        Part::LeftLeg => tr!("animator.part.left_leg"),
        Part::RightLeg => tr!("animator.part.right_leg"),
        Part::Gaze => tr!("animator.part.gaze"),
    }
}

pub fn sided_label(side: Side, part: Label) -> Label {
    tr!(
        "animator.marker.sided",
        side = side_label(side).as_str(),
        part = part.as_str()
    )
}

pub fn handle_label(handle: Handle) -> Label {
    let (side, part) = match handle {
        Handle::Centre => return tr!("animator.marker.centre"),
        Handle::LowerBody => return tr!("animator.marker.lower_body"),
        Handle::UpperBody => return tr!("animator.marker.upper_body"),
        Handle::Head => return tr!("animator.marker.head"),
        Handle::Shoulder(side) => (side, tr!("animator.marker.shoulder")),
        Handle::UpperArm(side) => (side, tr!("animator.marker.upper_arm")),
        Handle::Forearm(side) => (side, tr!("animator.marker.elbow")),
        Handle::Hand(side) => (side, tr!("animator.marker.hand")),
        Handle::Thigh(side) => (side, tr!("animator.marker.thigh")),
        Handle::Shin(side) => (side, tr!("animator.marker.knee")),
        Handle::Foot(side) => (side, tr!("animator.marker.foot")),
        Handle::Toes(side) => (side, tr!("animator.marker.toes")),
    };
    sided_label(side, part)
}

pub fn joint_axis_label(handle: Handle, dof: Dof) -> Label {
    match (handle, dof) {
        (Handle::Centre | Handle::LowerBody, Dof::Twist) => tr!("animator.joint.turn"),
        (Handle::Centre | Handle::LowerBody, Dof::Bend) => tr!("animator.joint.lean"),
        (Handle::Centre | Handle::LowerBody, Dof::Side) => tr!("animator.joint.tilt"),
        (_, Dof::Twist) => tr!("animator.joint.twist"),
        (Handle::Forearm(_) | Handle::Shin(_) | Handle::Toes(_), _) => tr!("animator.joint.bend"),
        (
            Handle::Shoulder(_) | Handle::UpperArm(_) | Handle::Hand(_) | Handle::Foot(_),
            Dof::Bend,
        ) => {
            tr!("animator.joint.up_down")
        }
        (Handle::Hand(_) | Handle::Foot(_), Dof::Side) => tr!("animator.joint.in_out"),
        (Handle::Thigh(_), Dof::Side) => tr!("animator.joint.open_close"),
        (Handle::UpperBody | Handle::Head, Dof::Side) => tr!("animator.joint.left_right"),
        (Handle::UpperBody | Handle::Head | Handle::Thigh(_), Dof::Bend)
        | (Handle::Shoulder(_) | Handle::UpperArm(_), Dof::Side) => {
            tr!("animator.joint.forward_back")
        }
    }
}

pub fn degrees(angle: f32) -> String {
    let rounded = angle.to_degrees().round() + 0.0;
    format!("{rounded}°")
}

pub fn emitter_setting_label(setting: EmitterSetting) -> Label {
    tr!(&format!("animator.liquid.setting.{}", setting.id()))
}

pub fn wind_setting_label(setting: WindSetting) -> Label {
    tr!(&format!("animator.wind.setting.{}", setting.id()))
}

pub fn prop_setting_label(setting: PropSetting) -> Label {
    tr!(&format!("animator.prop.setting.{}", setting.id()))
}

pub fn sound_setting_label(setting: SoundSetting) -> Label {
    tr!(&format!("animator.sound.setting.{}", setting.id()))
}

pub fn anchor_label() -> Label {
    tr!("animator.prop.anchor")
}

pub fn outside_parent_label() -> Label {
    tr!("animator.outside.parent")
}

pub fn root_label() -> Label {
    tr!("animator.outside.root")
}

pub fn follow_label() -> Label {
    tr!("animator.outside.follow")
}

pub fn cut_label() -> Label {
    tr!("animator.cut.track")
}

pub fn outfit_label() -> Label {
    tr!("animator.wardrobe.outfit")
}

pub fn slot_label(slot: PartSlot) -> Label {
    match slot {
        PartSlot::Top => tr!("animator.wardrobe.slot.top"),
        PartSlot::Bottom => tr!("animator.wardrobe.slot.bottom"),
        PartSlot::InnerTop => tr!("animator.wardrobe.slot.inner_top"),
        PartSlot::InnerBottom => tr!("animator.wardrobe.slot.inner_bottom"),
        PartSlot::Gloves => tr!("animator.wardrobe.slot.gloves"),
        PartSlot::Legwear => tr!("animator.wardrobe.slot.legwear"),
        PartSlot::Shoes => tr!("animator.wardrobe.slot.shoes"),
        PartSlot::Accessories => tr!("animator.wardrobe.slot.accessories"),
        PartSlot::Body => tr!("animator.wardrobe.slot.body"),
        PartSlot::Face => tr!("animator.wardrobe.slot.face"),
        PartSlot::Hair => tr!("animator.wardrobe.slot.hair"),
        PartSlot::Other => tr!("animator.wardrobe.slot.other"),
    }
}

pub fn holding_hand_label(side: Side) -> Label {
    match side {
        Side::Left => tr!("animator.hold.left_hand"),
        Side::Right => tr!("animator.hold.right_hand"),
    }
}

pub fn side_label(side: Side) -> Label {
    match side {
        Side::Left => tr!("animator.hand.left"),
        Side::Right => tr!("animator.hand.right"),
    }
}

pub fn finger_label(finger: usize) -> Label {
    match finger {
        0 => tr!("animator.hand.thumb"),
        1 => tr!("animator.hand.index"),
        2 => tr!("animator.hand.middle"),
        3 => tr!("animator.hand.ring"),
        _ => tr!("animator.hand.little"),
    }
}
