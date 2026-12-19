use std::sync::Arc;

use rikka_app::prelude::*;

const BLUR_EXTENT: u32 = 16;

pub(crate) fn fetched(url: &str) -> Option<Arc<[u8]>> {
    social_surface::pictures::fetched(url)
}

fn blurred(url: &str) -> Option<ImageSource> {
    let url = url.to_owned();
    fetch_blocking(("pixiv-blurred", url.clone()), move || {
        let bytes = social_surface::pictures::load(&url).map_err(|error| error.to_string())?;
        let tiny = rikka_image::read(&bytes[..])
            .decode()
            .and_then(|image| image.thumbnail(BLUR_EXTENT, BLUR_EXTENT))
            .map_err(|error| error.to_string())?;
        let (width, height) = tiny.dimensions();
        Ok::<_, String>(ImageSource::Rgba {
            width,
            height,
            pixels: Arc::from(tiny.into_rgba8()),
        })
    })
    .ready()
    .cloned()
}

pub(crate) fn framed(
    url: Option<&str>,
    width: f32,
    height: f32,
    radius: f32,
    hidden: bool,
) -> Element {
    let source = url.and_then(|url| match hidden {
        true => blurred(url),
        false => fetched(url).map(ImageSource::from),
    });
    let face = match source {
        Some(source) => motion::swap(
            hidden,
            image(source).fit(ImageFit::Cover).radius(radius).fill(),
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

pub(crate) fn shown(url: Option<&str>, width: f32, natural: (u32, u32)) -> Element {
    let aspect = match natural {
        (0, _) | (_, 0) => 1.0,
        (w, h) => w as f32 / h as f32,
    };
    let height = width / aspect;
    let picture = url.and_then(fetched);
    let ready = picture.is_some();
    let body = match picture {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Contain)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => container(spinner())
            .center()
            .size(Length::px(width), Length::px(height))
            .any(),
    };
    container(motion::swap(ready, body))
        .background(palette().surface_variant)
        .size(Length::px(width), Length::px(height))
        .any()
}

pub(crate) fn face(url: Option<&str>, name: &str, side: f32) -> Avatar {
    social_surface::pictures::face(url, name, side)
}
