use glam::Vec4;
use rikka_types::srgb;

pub(crate) fn to_displayed(linear: Vec4) -> Vec4 {
    let color = linear.truncate().map(srgb::from_linear);
    color.extend(linear.w)
}

pub(crate) fn to_linear(displayed: Vec4) -> Vec4 {
    let color = displayed.truncate().map(srgb::to_linear);
    color.extend(displayed.w)
}
