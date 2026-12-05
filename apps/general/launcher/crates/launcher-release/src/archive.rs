use std::fs::File;
use std::path::Path;

use crate::error::{Error, Result};

pub(crate) fn extract(archive: &Path, folder: &Path) -> Result<()> {
    let damaged = |source| Error::Archive {
        path: archive.to_owned(),
        source,
    };
    let file = File::open(archive).map_err(Error::io(archive))?;
    let mut entries = zip::ZipArchive::new(file).map_err(damaged)?;
    for index in 0..entries.len() {
        let mut entry = entries.by_index(index).map_err(damaged)?;
        let unsafe_entry = || Error::UnsafeEntry {
            path: archive.to_owned(),
            entry: entry.name().to_owned(),
        };
        if entry.is_symlink() {
            return Err(unsafe_entry());
        }
        let Some(relative) = entry.enclosed_name() else {
            return Err(unsafe_entry());
        };
        let target = folder.join(relative);
        if entry.is_dir() {
            std::fs::create_dir_all(&target).map_err(Error::io(&target))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(Error::io(parent))?;
        }
        let mut written = File::create_new(&target).map_err(Error::io(&target))?;
        std::io::copy(&mut entry, &mut written).map_err(Error::io(&target))?;
    }
    Ok(())
}
