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
    /// Whether some bytes could not be read in this encoding, so that writing `text` loses them.
    pub damaged: bool,
    pub stamp: Stamp,
}

impl TextFile {
    pub const LIMIT: u64 = 32 * 1024 * 1024;

    pub fn read(path: &Path) -> io::Result<TextFile> {
        TextFile::from_file(File::open(path)?, None)
    }

    pub fn read_as(path: &Path, encoding: &'static Encoding) -> io::Result<TextFile> {
        TextFile::from_file(File::open(path)?, Some(encoding))
    }

    pub fn from_file(file: File, declared: Option<&'static Encoding>) -> io::Result<TextFile> {
        let decoder = match declared {
            Some(encoding) => Decoder::new().declared(encoding),
            None => Decoder::new(),
        };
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
            damaged: decoded.damaged && !truncated,
            stamp: Stamp::from(&metadata),
        })
    }

    pub fn write(path: &Path, text: &str, format: Format) -> Result<Stamp> {
        let bytes = format.encode(text)?;
        let mut staged = Replace::new(path).stage()?;
        let stamp = TextFile::write_into(&mut staged, &bytes)?;
        staged.commit()?;
        Ok(stamp)
    }

    pub fn write_into<D: Write + AsFd>(draft: &mut D, bytes: &[u8]) -> io::Result<Stamp> {
        draft.write_all(bytes)?;
        draft.flush()?;
        let written = File::from(draft.as_fd().try_clone_to_owned()?).metadata()?;
        Ok(Stamp::from(&written))
    }
}
