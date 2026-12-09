use animator_sound::{DistanceModel, FadeShape, SILENCE_DB, SoundSetting};
use rikka_app::prelude::*;

pub(crate) fn fade_shape(shape: FadeShape) -> Label {
    match shape {
        FadeShape::Linear => tr!("animator.sound.fade.linear"),
        FadeShape::EqualPower => tr!("animator.sound.fade.equal_power"),
        FadeShape::Logarithmic => tr!("animator.sound.fade.logarithmic"),
        FadeShape::Exponential => tr!("animator.sound.fade.exponential"),
        FadeShape::SCurve => tr!("animator.sound.fade.s_curve"),
    }
}

pub(crate) fn distance_model(model: DistanceModel) -> Label {
    match model {
        DistanceModel::Inverse => tr!("animator.sound.model.inverse"),
        DistanceModel::Linear => tr!("animator.sound.model.linear"),
        DistanceModel::Exponential => tr!("animator.sound.model.exponential"),
    }
}

pub(crate) fn decibels(volume: f32) -> String {
    let shown = format!("{volume:+.1}");
    match volume <= SILENCE_DB {
        true => tr!("animator.sound.silent").to_string(),
        false => tr!("animator.sound.decibels", value = shown.as_str()).to_string(),
    }
}

pub(crate) fn level(setting: SoundSetting, value: f32) -> Label {
    match setting {
        SoundSetting::Volume => Label::from(decibels(value)),
        SoundSetting::Pan => {
            let shown = format!("{value:+.2}");
            tr!("animator.sound.pan_value", value = shown.as_str())
        }
        SoundSetting::Distance | SoundSetting::X | SoundSetting::Y | SoundSetting::Z => {
            let shown = format!("{value:.2}");
            tr!("animator.sound.metres_value", value = shown.as_str())
        }
    }
}

pub(crate) fn stage_source(name: &str) -> Label {
    tr!("animator.sound.source.stage", name = name)
}
