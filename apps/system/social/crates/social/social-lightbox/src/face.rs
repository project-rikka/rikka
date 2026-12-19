use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_image::{Format, ImageInfo};

use crate::frames::{Frames, Still};
use crate::picture::Picture;

const LARGEST: u32 = 4096;
const MOVING_SIDE: u32 = 2048;

#[derive(Clone, Debug)]
pub(crate) enum Face {
    Waiting,
    Failed,
    Still(ImageSource),
    Moving(Arc<Frames>),
}

impl Face {
    pub(crate) fn is_drawn(&self) -> bool {
        matches!(self, Face::Still(_) | Face::Moving(_))
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Look {
    pub(crate) face: Face,
    pub(crate) under: Option<ImageSource>,
    pub(crate) natural: Option<Size>,
}

impl Look {
    fn new(face: Face, under: Option<ImageSource>, natural: Option<Size>) -> Look {
        let drawn = under.is_some() || face.is_drawn();
        Look {
            face,
            under,
            natural: natural.filter(|_| drawn),
        }
    }
}

pub(crate) fn look(picture: &Picture) -> Look {
    let preview = picture.preview.clone().map(ImageSource::Bytes);
    let stated = picture.stated.or_else(|| previewed(picture));
    let waiting = |face: Face| Look::new(face, preview.clone(), stated);
    let bytes = match &picture.full {
        Fetch::Loading => return waiting(Face::Waiting),
        Fetch::Failed(_) => return waiting(Face::Failed),
        Fetch::Ready(bytes) => Arc::clone(&**bytes),
    };
    let info = match probed(&picture.key, &bytes) {
        Fetch::Loading => return waiting(Face::Waiting),
        Fetch::Failed(_) => return waiting(Face::Failed),
        Fetch::Ready(info) => info,
    };
    let face = match () {
        _ if picture.animated || info.format == Format::Gif => match moving(&picture.key, &bytes) {
            Fetch::Ready(frames) => Face::Moving(frames),
            Fetch::Loading => Face::Waiting,
            Fetch::Failed(_) => Face::Still(ImageSource::Bytes(Arc::clone(&bytes))),
        },
        _ if info.width.max(info.height) > LARGEST => match shrunk(&picture.key, &bytes) {
            Fetch::Ready(still) => Face::Still(still.source()),
            Fetch::Loading => Face::Waiting,
            Fetch::Failed(_) => Face::Failed,
        },
        _ => Face::Still(ImageSource::Bytes(Arc::clone(&bytes))),
    };
    let natural = match &face {
        Face::Moving(frames) => frames.size,
        _ => oriented(&info),
    };
    let under = match (&face, info.has_alpha()) {
        (Face::Waiting, _) | (_, false) => preview,
        _ => None,
    };
    Look::new(face, under, Some(natural))
}

fn oriented(info: &ImageInfo) -> Size {
    match info.orientation.swaps_axes() {
        true => Size::new(info.height as f32, info.width as f32),
        false => info.size(),
    }
}

fn previewed(picture: &Picture) -> Option<Size> {
    let bytes = Arc::clone(picture.preview.as_ref()?);
    fetch_blocking(
        ("social-lightbox-preview", picture.key.clone()),
        move || rikka_image::read(&bytes[..]).probe(),
    )
    .ready()
    .map(oriented)
}

fn probed(key: &str, bytes: &Arc<[u8]>) -> Fetch<ImageInfo> {
    let bytes = Arc::clone(bytes);
    fetch_blocking(("social-lightbox-probe", key.to_owned()), move || {
        rikka_image::read(&bytes[..]).probe()
    })
}

fn moving(key: &str, bytes: &Arc<[u8]>) -> Fetch<Frames> {
    let bytes = Arc::clone(bytes);
    fetch_blocking(("social-lightbox-frames", key.to_owned()), move || {
        Frames::decode(&bytes, MOVING_SIDE, MOVING_SIDE)
    })
}

fn shrunk(key: &str, bytes: &Arc<[u8]>) -> Fetch<Still> {
    let bytes = Arc::clone(bytes);
    fetch_blocking(("social-lightbox-shrunk", key.to_owned()), move || {
        let image = rikka_image::read(&bytes[..])
            .decode()?
            .thumbnail(LARGEST, LARGEST)?;
        let (width, height) = image.dimensions();
        Ok::<_, rikka_image::Error>(Still {
            width,
            height,
            pixels: Arc::from(image.into_rgba8()),
            delay: std::time::Duration::ZERO,
        })
    })
}
