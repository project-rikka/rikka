use std::io;
use std::path::Path;

pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

pub(crate) fn remove_left(path: &Path) {
    if let Err(error) = remove(path) {
        tracing::warn!("failed to remove {}: {error}", path.display());
    }
}
