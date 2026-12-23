use std::path::{Path, PathBuf};

use crate::error::{Error, Result};
use crate::read;

pub(crate) fn taken(file: &Path) -> Result<Vec<PathBuf>> {
    let listed = read(file)?;
    std::fs::remove_file(file).map_err(|source| Error::Write {
        path: file.to_owned(),
        source,
    })?;
    let (_, sources) = listed
        .split_once(": ")
        .ok_or_else(|| Error::Dependencies(file.to_owned()))?;
    Ok(sources
        .replace("\\\n", " ")
        .split_whitespace()
        .map(PathBuf::from)
        .collect())
}
