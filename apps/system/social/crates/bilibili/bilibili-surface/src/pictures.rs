use rikka_app::prelude::*;

const DENSITY: f32 = 2.0;

fn sized(url: &str, width: f32, height: f32) -> String {
    bilibili_api::sized_picture(url, (width * DENSITY) as u32, (height * DENSITY) as u32)
}

pub(crate) fn framed(url: &str, width: f32, height: f32, radius: f32) -> Element {
    let picture = (!url.is_empty())
        .then(|| social_surface::pictures::fetched(&sized(url, width, height)))
        .flatten();
    let face = match picture {
        Some(bytes) => motion::swap(
            true,
            image(bytes).fit(ImageFit::Cover).radius(radius).fill(),
        ),
        None => Element::empty(),
    };
    container(face)
        .background(palette().surface_variant)
        .radius(radius)
        .size(Length::px(width), Length::px(height))
        .clip_content()
        .any()
}

pub(crate) fn cover(url: &str, width: f32, radius: f32) -> Element {
    framed(url, width, width * 9.0 / 16.0, radius)
}

pub(crate) fn natural(url: &str, width: f32, size: (u32, u32)) -> Element {
    let height = match size {
        (0, _) | (_, 0) => width,
        (w, h) => width * h as f32 / w as f32,
    };
    let picture = social_surface::pictures::fetched(&bilibili_api::sized_picture(
        url,
        (width * DENSITY) as u32,
        0,
    ));
    let ready = picture.is_some();
    let body = match picture {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Contain)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => spacer().size(Length::px(width), Length::px(height)).any(),
    };
    container(motion::swap(ready, body))
        .background(palette().surface_variant)
        .radius(Corner::Detail)
        .size(Length::px(width), Length::px(height))
        .clip_content()
        .any()
}

pub(crate) fn emote(url: &str, side: f32) -> Element {
    let picture = social_surface::pictures::fetched(&bilibili_api::sized_picture(
        url,
        (side * DENSITY) as u32,
        0,
    ));
    match picture {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Contain)
            .size(Length::px(side), Length::px(side))
            .any(),
        None => spacer().size(Length::px(side), Length::px(side)).any(),
    }
}

pub(crate) fn face(url: &str, name: &str, side: f32) -> Avatar {
    let url = (!url.is_empty()).then(|| sized(url, side, side));
    social_surface::pictures::face(url.as_deref(), name, side)
}
