use std::collections::HashSet;
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;

use crate::error::{Error, Result};

const BLOCK: u64 = 512;

pub fn disk_usage(path: &Path) -> Result<u64> {
    let mut seen = HashSet::new();
    let mut total = 0;
    let mut pending = vec![path.to_path_buf()];
    while let Some(next) = pending.pop() {
        let metadata = match fs::symlink_metadata(&next) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(Error::at(&next)(error)),
            Ok(metadata) => metadata,
        };
        if seen.insert((metadata.dev(), metadata.ino())) {
            total += metadata.blocks() * BLOCK;
        }
        if !metadata.is_dir() {
            continue;
        }
        let entries = match fs::read_dir(&next) {
            Err(error) if error.kind() == ErrorKind::NotFound => continue,
            Err(error) => return Err(Error::at(&next)(error)),
            Ok(entries) => entries,
        };
        for entry in entries {
            pending.push(entry.map_err(Error::at(&next))?.path());
        }
    }
    Ok(total)
}
