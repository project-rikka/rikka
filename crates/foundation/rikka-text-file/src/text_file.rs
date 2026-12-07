use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::AsFd;
use std::path::Path;

use rikka_encoding::{Decoder, Encoding};
use rikka_fs::Replace;

use crate::error::Result;
use crate::format::Format;
use crate::stamp::Stamp;

#[derive(Clone, Debug)]
pub struct TextFile {
    pub text: String,
    pub format: Format,
    pub truncated: bool,
    pub stamp: Stamp,
}

impl TextFile {
    pub const LIMIT: u64 = 32 * 1024 * 1024;

    pub fn read(path: &Path) -> io::Result<TextFile> {
        TextFile::decode(path, Decoder::new())
    }

    pub fn read_as(path: &Path, encoding: &'static Encoding) -> io::Result<TextFile> {
        TextFile::decode(path, Decoder::new().declared(encoding))
    }

    pub fn write(path: &Path, text: &str, format: Format) -> Result<Stamp> {
        let bytes = format.encode(text)?;
        let mut staged = Replace::new(path).stage()?;
        staged.write_all(&bytes)?;
        let written = File::from(staged.as_fd().try_clone_to_owned()?).metadata()?;
        staged.commit()?;
        Ok(Stamp::from(&written))
    }

    fn decode(path: &Path, decoder: Decoder<'_>) -> io::Result<TextFile> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let length = metadata.len();
        let mut bytes =
            Vec::with_capacity(usize::try_from(length.min(Self::LIMIT)).unwrap_or_default());
        file.take(Self::LIMIT).read_to_end(&mut bytes)?;

        let truncated = length > Self::LIMIT;
        let decoded = decoder.truncated(truncated).decode(bytes);
        Ok(TextFile {
            text: decoded.text,
            format: Format::new(decoded.encoding, decoded.bom),
            truncated,
            stamp: Stamp::from(&metadata),
        })
    }
}
