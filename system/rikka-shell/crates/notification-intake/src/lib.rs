use std::sync::Arc;

use rikka_notifications::{Image, Notification};
use rikka_open::Link;

pub const LONGEST_SIDE: u32 = 256;

#[must_use]
pub fn admitted(mut notification: Notification) -> Notification {
    notification
        .body
        .links
        .retain(|link| Link::parse(&link.href).is_ok());
    if let Some(Image::Pixels(picture)) = &mut notification.image
        && picture.width.max(picture.height) > LONGEST_SIDE
    {
        match shrunk(picture.width, picture.height, &picture.pixels) {
            Ok(shrunk) => {
                (picture.width, picture.height) = shrunk.dimensions();
                picture.pixels = Arc::from(shrunk.into_rgba8());
            }
            Err(error) => {
                tracing::warn!("dropped a notification picture: {error}");
                notification.image = None;
            }
        }
    }
    notification
}

fn shrunk(width: u32, height: u32, pixels: &[u8]) -> rikka_image::Result<rikka_image::Image> {
    rikka_image::Image::from_rgba8(width, height, pixels.to_vec())?
        .thumbnail(LONGEST_SIDE, LONGEST_SIDE)
}
