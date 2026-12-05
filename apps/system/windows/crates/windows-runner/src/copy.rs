use std::fs;
use std::io;
use std::os::unix::fs::symlink;
use std::path::Path;

use crate::error::{Error, Result};

pub(crate) fn copy_tree(source: &Path, destination: &Path) -> Result<()> {
    let metadata = fs::symlink_metadata(source).map_err(Error::io(source))?;
    let kind = metadata.file_type();
    if kind.is_dir() {
        fs::create_dir(destination).map_err(Error::io(destination))?;
        for entry in fs::read_dir(source).map_err(Error::io(source))? {
            let entry = entry.map_err(Error::io(source))?;
            copy_tree(&entry.path(), &destination.join(entry.file_name()))?;
        }
        fs::set_permissions(destination, metadata.permissions()).map_err(Error::io(destination))
    } else if kind.is_symlink() {
        let target = fs::read_link(source).map_err(Error::io(source))?;
        symlink(target, destination).map_err(Error::io(destination))
    } else if kind.is_file() {
        fs::copy(source, destination)
            .map(drop)
            .map_err(Error::io(destination))
    } else {
        Err(Error::io(source)(io::Error::new(
            io::ErrorKind::Unsupported,
            "special files cannot be imported",
        )))
    }
}
