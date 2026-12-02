use rikka_image::{ColorType, Image};

pub(crate) use crate::gradient::gradient;
use rikka_types::Color;

pub(crate) fn opaque_gradient(width: u32, height: u32) -> Image {
    gradient(width, height).convert(ColorType::Rgb8)
}

pub(crate) fn solid(width: u32, height: u32, color: Color, layout: ColorType) -> Image {
    Image::filled(width, height, layout, color).expect("valid size")
}

pub(crate) fn close(left: Color, right: Color) -> bool {
    let tolerance = 2.0 / 255.0;
    (left.r - right.r).abs() <= tolerance
        && (left.g - right.g).abs() <= tolerance
        && (left.b - right.b).abs() <= tolerance
        && (left.a - right.a).abs() <= tolerance
}
