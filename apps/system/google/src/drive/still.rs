use std::path::Path;

use google_locker::Thumbnail;
use rikka_image::WebP;
use rikka_media::{Kind, PixelSize};

const SIDE: u32 = 256;
const QUALITY: u8 = 80;

pub(super) fn thumbnail_of(path: &Path) -> Option<Thumbnail> {
    if !matches!(
        rikka_media_format::kind(path),
        Some(Kind::Picture | Kind::Movie)
    ) {
        return None;
    }
    let still = rikka_media::still_with_max_size(path, PixelSize::new(SIDE, SIDE))
        .inspect_err(|error| tracing::debug!("failed to draw a thumbnail: {error}"))
        .ok()?;
    let picture = still
        .write(WebP)
        .quality(QUALITY)
        .to_bytes()
        .inspect_err(|error| tracing::debug!("failed to encode a thumbnail: {error}"))
        .ok()?;
    Some(Thumbnail {
        width: still.width(),
        height: still.height(),
        picture,
    })
}
