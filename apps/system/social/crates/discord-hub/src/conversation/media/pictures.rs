use std::sync::Arc;

use discord_core::Picture;
use rikka_app::prelude::*;
use social_lightbox::Frames;

use crate::pictures;

pub fn frames(picture: &Picture, side: f32, bound: Size) -> Option<Arc<Frames>> {
    let bytes = pictures::fetched(picture, side)?;
    match decoded_frames(picture, bytes, bound) {
        Fetch::Ready(frames) => Some(frames),
        _ => None,
    }
}

fn decoded_frames(picture: &Picture, bytes: Arc<[u8]>, bound: Size) -> Fetch<Frames> {
    let (width, height) = (bound.width.ceil() as u32, bound.height.ceil() as u32);
    fetch_blocking(
        ("discord-frames", picture.url().to_owned(), width, height),
        move || Frames::decode(&bytes, width.max(1) * 2, height.max(1) * 2),
    )
}
