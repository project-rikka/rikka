use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::codec::{Reader, Writer};
use crate::error::DecodeError;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SourceStamp {
    path: PathBuf,
    length: u64,
    modified: u128,
}

impl SourceStamp {
    pub fn read(path: &Path) -> io::Result<SourceStamp> {
        let metadata = std::fs::metadata(path)?;
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |since| since.as_nanos());
        Ok(SourceStamp {
            path: path.to_path_buf(),
            length: metadata.len(),
            modified,
        })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn cache_name(&self, extension: &str) -> String {
        let hash = rikka_types::fnv1a(self.path.as_os_str().as_encoded_bytes());
        format!("{hash:016x}.{extension}")
    }

    pub fn write(&self, out: &mut Writer<'_>) {
        out.bytes(self.path.as_os_str().as_encoded_bytes());
        out.put(&self.length);
        out.put(&self.modified);
    }

    pub fn matches_stored(&self, input: &mut Reader<'_>) -> Result<bool, DecodeError> {
        let path = input.bytes()?;
        let length: u64 = input.get()?;
        let modified: u128 = input.get()?;
        Ok(path == self.path.as_os_str().as_encoded_bytes()
            && length == self.length
            && modified == self.modified)
    }
}
