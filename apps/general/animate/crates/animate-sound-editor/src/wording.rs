use animate_sound::{DistanceModel, FadeShape, SILENCE_DB, SoundSetting};
use rikka_app::prelude::*;

pub(crate) fn fade_shape(shape: FadeShape) -> Label {
    match shape {
        FadeShape::Linear => tr!("animate.sound.fade.linear"),
        FadeShape::EqualPower => tr!("animate.sound.fade.equal_power"),
        FadeShape::Logarithmic => tr!("animate.sound.fade.logarithmic"),
        FadeShape::Exponential => tr!("animate.sound.fade.exponential"),
        FadeShape::SCurve => tr!("animate.sound.fade.s_curve"),
    }
}

pub(crate) fn distance_model(model: DistanceModel) -> Label {
    match model {
        DistanceModel::Inverse => tr!("animate.sound.model.inverse"),
        DistanceModel::Linear => tr!("animate.sound.model.linear"),
        DistanceModel::Exponential => tr!("animate.sound.model.exponential"),
    }
}

pub(crate) fn decibels(volume: f32) -> String {
    let shown = format!("{volume:+.1}");
    match volume <= SILENCE_DB {
        true => tr!("animate.sound.silent").to_string(),
        false => tr!("animate.sound.decibels", value = shown.as_str()).to_string(),
    }
}

pub(crate) fn level(setting: SoundSetting, value: f32) -> Label {
    match setting {
        SoundSetting::Volume => Label::from(decibels(value)),
        SoundSetting::Pan => {
            let shown = format!("{value:+.2}");
            tr!("animate.sound.pan_value", value = shown.as_str())
        }
        SoundSetting::Distance | SoundSetting::X | SoundSetting::Y | SoundSetting::Z => {
            let shown = format!("{value:.2}");
            tr!("animate.sound.metres_value", value = shown.as_str())
        }
    }
}

pub(crate) fn stage_source(name: &str) -> Label {
    tr!("animate.sound.source.stage", name = name)
}
