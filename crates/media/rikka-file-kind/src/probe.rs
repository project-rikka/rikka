use std::fs::{File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use rikka_media_format::Extent;

use crate::catalog;
use crate::format::Format;
use crate::kind::Kind;
use crate::textual::is_probably_text;

const HEADER: u64 = 8 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Media {
    pub format: Format,
    pub extent: Option<Extent>,
    pub bytes: u64,
    /// Whether the file also reads as text, whatever its kind.
    pub textual: bool,
    /// Tells one state of the file's content from another; it changes when the file is rewritten.
    pub stamp: u64,
}

impl Media {
    #[must_use]
    pub fn kind(self) -> Kind {
        self.format.kind()
    }
}

pub fn probe(path: &Path) -> io::Result<Option<Media>> {
    probe_file(path, File::open(path)?)
}

pub fn probe_file(path: &Path, file: File) -> io::Result<Option<Media>> {
    let metadata = file.metadata()?;
    if metadata.is_dir() {
        return Err(io::Error::from(io::ErrorKind::IsADirectory));
    }
    let bytes = metadata.len();

    let mut header = Vec::new();
    file.take(HEADER).read_to_end(&mut header)?;

    let textual = is_probably_text(&header);
    let format = catalog::identify(path, &header).or(textual.then_some(catalog::TEXT));

    Ok(format.map(|format| Media {
        format,
        extent: format.extent(&header),
        bytes,
        textual,
        stamp: stamp_of(&metadata),
    }))
}

fn stamp_of(metadata: &Metadata) -> u64 {
    let mut hasher = DefaultHasher::new();
    (
        metadata.ino(),
        metadata.len(),
        metadata.mtime(),
        metadata.mtime_nsec(),
    )
        .hash(&mut hasher);
    hasher.finish()
}
