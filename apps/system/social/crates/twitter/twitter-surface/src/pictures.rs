use std::path::Path;
use std::sync::Arc;

use rikka_app::prelude::*;
use twitter_core::{PictureSize, User, sized_picture};

const DENSITY: f32 = 2.0;

#[derive(Clone, Debug)]
pub(crate) struct Picture {
    source: ImageSource,
    natural: Option<(f32, f32)>,
}

fn natural(probed: Result<rikka_image::ImageInfo, rikka_image::Error>) -> Option<(f32, f32)> {
    match probed {
        Ok(info) if info.orientation.swaps_axes() => Some((info.height as f32, info.width as f32)),
        Ok(info) => Some((info.width as f32, info.height as f32)),
        Err(error) => {
            tracing::debug!("failed to read a picture's size: {error}");
            None
        }
    }
}

impl Picture {
    pub(crate) fn from_bytes(bytes: Arc<[u8]>) -> Picture {
        Picture {
            natural: natural(rikka_image::read(&bytes[..]).probe()),
            source: ImageSource::from(bytes),
        }
    }

    fn from_file(path: &Path) -> Picture {
        Picture {
            natural: natural(rikka_image::read(path).probe()),
            source: ImageSource::file(path),
        }
    }

    pub(crate) fn source(&self) -> ImageSource {
        self.source.clone()
    }

    pub(crate) fn image(&self) -> Image {
        let shown = image(self.source());
        match self.natural {
            Some((width, height)) => shown.natural_size(width, height),
            None => shown,
        }
    }
}

pub(crate) fn fetched(url: &str) -> Option<Picture> {
    fetching(url).ready().cloned()
}

pub(crate) fn fetching(url: &str) -> Fetch<Picture> {
    let url = url.to_owned();
    fetch_blocking(("twitter-picture", url.clone()), move || {
        bytes_of(&url).map(Picture::from_bytes)
    })
}

pub(crate) fn local(path: &Path) -> Option<Picture> {
    let path = path.to_owned();
    fetch_blocking(("twitter-local-picture", path.clone()), move || {
        Ok::<_, std::convert::Infallible>(Picture::from_file(&path))
    })
    .ready()
    .cloned()
}

pub(crate) fn media_url(url: &str, shown: f32) -> String {
    sized_picture(url, PictureSize::for_pixels((shown * DENSITY) as u32))
}

fn bytes_of(url: &str) -> Result<Arc<[u8]>, rikka_net::Error> {
    social_surface::pictures::load(url)
}

pub(crate) fn face(user: &User, side: f32) -> Avatar {
    let picture = user
        .avatar
        .as_ref()
        .and_then(|avatar| fetched(&avatar.url_for((side * DENSITY) as u32)))
        .map(|picture| picture.source());
    let face = avatar(user.name.clone()).extent(side).picture(picture);
    if user.square {
        face.radius(side * 0.18)
    } else {
        face
    }
}

pub(crate) fn picture(url: &str, shown: f32) -> Option<Picture> {
    fetched(&media_url(url, shown))
}
