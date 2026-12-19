use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pixiv_api::{Error, Result, Ugoira};
use rikka_archive::Archive;
use rikka_image::{Frame, GifWriter, Loops};
use rikka_net::Bytes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Still {
    pub picture: Arc<[u8]>,
    pub delay: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animation {
    pub frames: Vec<Still>,
}

impl Animation {
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.frames.iter().map(|frame| frame.delay).sum()
    }
}

pub(crate) fn unpack(zip: Bytes, ugoira: &Ugoira) -> Result<Animation> {
    let mut archive = Archive::from_reader(Cursor::new(zip)).map_err(Error::unreadable)?;
    let frames = ugoira
        .frames
        .iter()
        .map(|frame| {
            let picture = archive
                .read_entry_by_name(&frame.file)
                .map_err(|error| Error::Unreadable(format!("{}: {error}", frame.file)))?;
            Ok(Still {
                picture: picture.into(),
                delay: frame.delay,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Animation { frames })
}

pub(crate) fn write_gif(animation: &Animation, path: &Path) -> Result<()> {
    let mut writer: Option<GifWriter> = None;
    for still in &animation.frames {
        let image = rikka_image::read(&still.picture[..])
            .decode()
            .map_err(Error::unreadable)?;
        let (width, height) = image.dimensions();
        let gif = match &mut writer {
            Some(gif) => gif,
            None => writer.insert(
                GifWriter::create(path, width, height, Loops::Infinite)
                    .map_err(|error| Error::Storage(error.to_string()))?,
            ),
        };
        gif.push(Frame::new(image, still.delay))
            .map_err(|error| Error::Storage(error.to_string()))?;
    }
    writer
        .ok_or_else(|| Error::Unreadable("the animation has no frames".to_owned()))?
        .finish()
        .map_err(|error| Error::Storage(error.to_string()))
}
