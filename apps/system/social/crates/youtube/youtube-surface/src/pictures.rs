use std::sync::Arc;

use rikka_app::prelude::*;
use youtube_api::Thumbnails;

const DENSITY: f32 = 2.0;

pub(crate) fn picture(thumbnails: &Thumbnails, width: f32) -> Option<Arc<[u8]>> {
    let pixels = (width * DENSITY).round() as u32;
    social_surface::pictures::fetched(thumbnails.fitting(pixels)?)
}

pub(crate) fn framed(thumbnails: &Thumbnails, width: f32, height: f32, radius: f32) -> Element {
    let face = match picture(thumbnails, width) {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Cover)
            .radius(radius)
            .fill()
            .any(),
        None => Element::empty(),
    };
    container(face)
        .background(palette().surface_variant)
        .radius(radius)
        .size(Length::px(width), Length::px(height))
        .clip_content()
        .any()
}

pub(crate) fn round(thumbnails: &Thumbnails, name: &str, side: f32) -> Element {
    let picture = picture(thumbnails, side);
    avatar(name.to_owned())
        .picture(picture.map(ImageSource::from))
        .extent(side)
        .any()
}
