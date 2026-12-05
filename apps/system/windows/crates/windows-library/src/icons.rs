use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rikka_image::{Filter, Format, Image, Png};
use windows_pe::{IconGroup, Pe};

use crate::error::{Result, io};
use crate::id::AppId;
use crate::library::windows_folder;

const FOLDER: &str = "icons";

pub(crate) const ICON_SIDE: u32 = 256;

pub(crate) const MAX_IMAGE_BYTES: u64 = 512 * 1024 * 1024;

pub(crate) const MAX_ICON_SIDE: u32 = 1024;

const ICO_EXTENSION: &str = "ico";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSource {
    pub path: PathBuf,
    pub index: i32,
}

impl IconSource {
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> IconSource {
        IconSource {
            path: path.into(),
            index: 0,
        }
    }

    pub fn render(&self) -> Result<Option<Image>> {
        read_icon(self)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Icons {
    folder: PathBuf,
}

impl Icons {
    pub fn open() -> Result<Icons> {
        Ok(Icons::new(windows_folder()?))
    }

    #[must_use]
    pub fn new(windows_folder: impl AsRef<Path>) -> Icons {
        Icons {
            folder: windows_folder.as_ref().join(FOLDER),
        }
    }

    #[must_use]
    pub fn path(&self, id: &AppId) -> PathBuf {
        self.folder.join(format!("{id}.png"))
    }

    pub fn extract(&self, id: &AppId, source: &IconSource) -> Result<Option<PathBuf>> {
        let path = self.path(id);
        let Some(image) = read_icon(source)? else {
            self.remove(id)?;
            return Ok(None);
        };
        let image = match image.dimensions() == (ICON_SIDE, ICON_SIDE) {
            true => image,
            false => image.resize_exact(ICON_SIDE, ICON_SIDE, Filter::Lanczos3)?,
        };
        let encoded = image.encode(Png)?;
        rikka_fs::replace(&path, encoded).map_err(io("write", &path))?;
        Ok(Some(path))
    }

    pub fn remove(&self, id: &AppId) -> Result<()> {
        let path = self.path(id);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(io("remove", path)(error)),
            _ => Ok(()),
        }
    }
}

fn read_icon(source: &IconSource) -> Result<Option<Image>> {
    let length = fs::metadata(&source.path)
        .map_err(io("inspect", &source.path))?
        .len();
    if length > MAX_IMAGE_BYTES {
        tracing::debug!(path = %source.path.display(), length, "icon source is too large");
        return Ok(None);
    }
    let bytes = fs::read(&source.path).map_err(io("read", &source.path))?;
    let is_ico = source
        .path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(ICO_EXTENSION));
    let image = match is_ico {
        true => decode_ico(&bytes),
        false => decode_executable(&bytes, source.index),
    };
    match image {
        Ok(image) => Ok(image),
        Err(reason) => {
            tracing::debug!(path = %source.path.display(), %reason, "no usable icon");
            Ok(None)
        }
    }
}

fn decode_ico(bytes: &[u8]) -> std::result::Result<Option<Image>, String> {
    rikka_image::read(bytes)
        .format(Format::Ico)
        .decode()
        .map(Some)
        .map_err(|error| error.to_string())
}

fn decode_executable(bytes: &[u8], index: i32) -> std::result::Result<Option<Image>, String> {
    let pe = Pe::parse(bytes).map_err(|error| error.to_string())?;
    let groups = pe
        .resources()
        .map_err(|error| error.to_string())?
        .icon_groups();
    let Some(group) = select_group(&groups, index) else {
        return Ok(None);
    };
    let rgba = group.rgba(ICON_SIDE).map_err(|error| error.to_string())?;
    if rgba.width.max(rgba.height) > MAX_ICON_SIDE {
        return Err(format!(
            "icon of {}x{} is too large",
            rgba.width, rgba.height
        ));
    }
    Image::from_rgba8(rgba.width, rgba.height, rgba.pixels)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn select_group<'a, 'b>(groups: &'b [IconGroup<'a>], index: i32) -> Option<&'b IconGroup<'a>> {
    let chosen = match u32::try_from(index) {
        Ok(position) => groups.get(position as usize),
        Err(_) => groups
            .iter()
            .find(|group| group.name.id() == Some(index.unsigned_abs())),
    };
    chosen.or_else(|| groups.first())
}
