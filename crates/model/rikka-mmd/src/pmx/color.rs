use rikka_model_core::glam::Vec3;
use rikka_types::srgb;

pub(crate) fn to_linear(displayed: Vec3) -> Vec3 {
    Vec3::from_array(displayed.to_array().map(srgb::to_linear))
}

pub(crate) fn to_displayed(linear: Vec3) -> Vec3 {
    Vec3::from_array(linear.to_array().map(srgb::from_linear))
}
