use animator_body::Panel;
use animator_edit::Channel;
use rikka_i18n::{Label, tr};

use crate::vocabulary::{KeyRange, Section, ShadowMode, Viewpoint};

pub(crate) fn section(section: Section) -> Label {
    match section {
        Section::Curve => tr!("animator.mmd.section.curve"),
        Section::Model => tr!("animator.mmd.section.model"),
        Section::Bone => tr!("animator.mmd.section.bone"),
        Section::Facial => tr!("animator.mmd.section.facial"),
        Section::Camera => tr!("animator.mmd.section.camera"),
        Section::Light => tr!("animator.mmd.section.light"),
        Section::Shadow => tr!("animator.mmd.section.shadow"),
        Section::Accessory => tr!("animator.mmd.section.accessory"),
        Section::View => tr!("animator.mmd.section.view"),
        Section::Play => tr!("animator.mmd.section.play"),
    }
}

pub(crate) fn folded(of: Section) -> Label {
    match of {
        Section::Bone => tr!("animator.mmd.folded.bone"),
        Section::Facial => tr!("animator.mmd.folded.facial"),
        Section::Camera => tr!("animator.mmd.folded.camera"),
        Section::Light => tr!("animator.mmd.folded.light"),
        Section::Shadow => tr!("animator.mmd.folded.shadow"),
        Section::Accessory => tr!("animator.mmd.folded.accessory"),
        Section::Curve | Section::Model | Section::View | Section::Play => section(of),
    }
}

pub(crate) fn channel(channel: Channel) -> Label {
    match channel {
        Channel::X => tr!("animator.mmd.channel.x"),
        Channel::Y => tr!("animator.mmd.channel.y"),
        Channel::Z => tr!("animator.mmd.channel.z"),
        Channel::Rotation => tr!("animator.mmd.channel.rotation"),
        Channel::Distance => tr!("animator.mmd.channel.distance"),
        Channel::ViewAngle => tr!("animator.mmd.channel.view_angle"),
        Channel::Value => tr!("animator.mmd.channel.value"),
    }
}

pub(crate) fn range(range: KeyRange) -> Label {
    match range {
        KeyRange::All => tr!("animator.mmd.range.all"),
        KeyRange::Morphs => tr!("animator.mmd.range.morphs"),
        KeyRange::Bones => tr!("animator.mmd.range.bones"),
        KeyRange::ChosenBones => tr!("animator.mmd.range.chosen_bones"),
        KeyRange::ChosenMorphs => tr!("animator.mmd.range.chosen_morphs"),
    }
}

pub(crate) fn panel(panel: Panel) -> Label {
    match panel {
        Panel::Eye => tr!("animator.mmd.facial.eye"),
        Panel::Mouth => tr!("animator.mmd.facial.mouth"),
        Panel::Eyebrow => tr!("animator.mmd.facial.eyebrow"),
        Panel::Other => tr!("animator.mmd.facial.other"),
    }
}

pub(crate) fn viewpoint(viewpoint: Viewpoint) -> Label {
    match viewpoint {
        Viewpoint::Front => tr!("animator.mmd.view.front"),
        Viewpoint::Back => tr!("animator.mmd.view.back"),
        Viewpoint::Top => tr!("animator.mmd.view.top"),
        Viewpoint::Left => tr!("animator.mmd.view.left"),
        Viewpoint::Right => tr!("animator.mmd.view.right"),
        Viewpoint::Bottom => tr!("animator.mmd.view.bottom"),
    }
}

pub(crate) fn shadow_mode(mode: ShadowMode) -> Label {
    match mode {
        ShadowMode::Off => tr!("animator.mmd.shadow.off"),
        ShadowMode::Near => tr!("animator.mmd.shadow.near"),
        ShadowMode::Far => tr!("animator.mmd.shadow.far"),
    }
}
