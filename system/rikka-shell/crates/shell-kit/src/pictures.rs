use std::path::Path;

use rikka_image::{Compression, Error, Filter, Image, Png};
use rikka_ui::{Feed, ImageSource};

const COMPRESSION: Compression = Compression::Fast;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Within {
    Cover,
    Contain,
}

#[derive(Clone, Debug)]
pub struct Developed {
    pub width: u32,
    pub height: u32,
    picture: Feed,
}

impl Developed {
    #[must_use]
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Developed {
        Developed {
            width,
            height,
            picture: Feed::still(width, height, pixels),
        }
    }

    #[must_use]
    pub fn source(&self) -> ImageSource {
        ImageSource::Feed(self.picture.clone())
    }
}

impl From<Image> for Developed {
    fn from(image: Image) -> Developed {
        let (width, height) = image.dimensions();
        Developed::from_rgba8(width, height, image.into_rgba8())
    }
}

pub fn png(picture: &Image) -> Result<Vec<u8>, Error> {
    picture.write(Png).compression(COMPRESSION).to_bytes()
}

pub fn develop(path: &Path, bounds: Option<(u32, u32)>, within: Within) -> Result<Image, String> {
    let failed = |error| format!("{}: {error}", path.display());
    let image = Image::open(path).map_err(failed)?;
    match bounds.and_then(|bounds| shrunk(image.dimensions(), bounds, within)) {
        Some((width, height)) => image
            .resize_exact(width, height, Filter::Lanczos3)
            .map_err(failed),
        None => Ok(image),
    }
}

fn shrunk(
    (width, height): (u32, u32),
    (wide, tall): (u32, u32),
    within: Within,
) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let across = f64::from(wide) / f64::from(width);
    let down = f64::from(tall) / f64::from(height);
    let factor = match within {
        Within::Cover => across.max(down),
        Within::Contain => across.min(down),
    };
    let side = |length: u32| {
        let scaled = f64::from(length) * factor;
        let rounded = match within {
            Within::Cover => scaled.ceil(),
            Within::Contain => scaled.floor(),
        };
        (rounded as u32).max(1)
    };
    (factor < 1.0).then(|| (side(width), side(height)))
}
