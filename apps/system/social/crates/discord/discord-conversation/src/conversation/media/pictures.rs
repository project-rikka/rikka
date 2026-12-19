use std::sync::Arc;
use std::time::Duration;

use discord_core::Picture;
use discord_parts::pictures;
use rikka_app::prelude::*;
use rikka_ui::ImageSource;
use social_lightbox::Still;

const BLUR: u32 = 12;

pub(crate) fn blurred(picture: &Picture) -> Option<ImageSource> {
    let bytes = pictures::fetched(picture, 64.0)?;
    let decoded = fetch_blocking(("discord-blurred", picture.url().to_owned()), move || {
        shrink(&bytes)
    });
    match decoded {
        Fetch::Ready(still) => Some(still.source()),
        _ => None,
    }
}

fn shrink(bytes: &[u8]) -> rikka_image::Result<Still> {
    let still = rikka_image::read(bytes).decode()?.thumbnail(BLUR, BLUR)?;
    let (width, height) = still.dimensions();
    let pixels: Vec<u8> = still.into_rgba8();
    Ok(Still {
        width,
        height,
        pixels: Arc::from(pixels),
        delay: Duration::ZERO,
    })
}
