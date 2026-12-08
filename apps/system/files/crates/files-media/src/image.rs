use std::fs::File;
use std::io::Seek;
use std::path::{Path, PathBuf};

use rikka_archive::StreamCompression;

use crate::error::Error;
use crate::probe::{self, Probe};

pub use crate::probe::Layout;

const DISC_EXTENSIONS: &[&str] = &["iso"];
const DISK_EXTENSIONS: &[&str] = &["iso", "img", "raw"];
const COMPRESSED_EXTENSIONS: &[&str] = &["xz", "gz", "zst", "bz2"];
const ZSTD_EXTENSION: &str = "zst";
const RAW_EXTENSION: &str = "img";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Raw,
    Extract,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub path: PathBuf,
    pub size: u64,
    pub compression: Option<StreamCompression>,
    pub layout: Layout,
    pub label: Option<String>,
}

impl Image {
    pub fn inspect(path: &Path) -> Result<Image, Error> {
        let mut file = File::open(path).map_err(read)?;
        let size = file.metadata().map_err(read)?.len();
        let head = probe::read_head(&mut file).map_err(read)?;
        let compression = StreamCompression::sniff(&head);
        let Probe { layout, label } = match compression {
            Some(compression) => {
                file.rewind().map_err(read)?;
                let mut decoder = compression
                    .decoder(file)
                    .map_err(|error| Error::Read(error.to_string()))?;
                probe::probe_head(&probe::read_head(&mut decoder).map_err(read)?)
            }
            None => probe::probe(&head, &mut file).map_err(read)?,
        };
        Ok(Image {
            path: path.to_owned(),
            size,
            compression,
            layout,
            label,
        })
    }

    #[must_use]
    pub fn method(&self) -> Method {
        match (self.layout, self.compression) {
            (Layout::Iso { uefi: true }, None) => Method::Extract,
            _ => Method::Raw,
        }
    }

    #[must_use]
    pub fn content_size(&self) -> Option<u64> {
        self.compression.is_none().then_some(self.size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackupFormat {
    Raw,
    Zstd,
}

impl BackupFormat {
    #[must_use]
    pub fn from_path(path: &Path) -> Option<BackupFormat> {
        let name = path.file_name()?.to_str()?.to_ascii_lowercase();
        let (stem, extension) = name.rsplit_once('.')?;
        match extension {
            RAW_EXTENSION => Some(BackupFormat::Raw),
            ZSTD_EXTENSION if stem.ends_with(".img") => Some(BackupFormat::Zstd),
            _ => None,
        }
    }

    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            BackupFormat::Raw => "img",
            BackupFormat::Zstd => "img.zst",
        }
    }
}

#[must_use]
pub fn is_image(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let inner = match name.rsplit_once('.') {
        Some((stem, extension)) if COMPRESSED_EXTENSIONS.contains(&extension) => stem,
        _ => name.as_str(),
    };
    has_extension(inner, DISK_EXTENSIONS)
}

#[must_use]
pub fn is_disc_image(name: &str) -> bool {
    has_extension(&name.to_ascii_lowercase(), DISC_EXTENSIONS)
}

fn has_extension(name: &str, extensions: &[&str]) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(stem, extension)| !stem.is_empty() && extensions.contains(&extension))
}

fn read(error: std::io::Error) -> Error {
    Error::Read(error.to_string())
}
