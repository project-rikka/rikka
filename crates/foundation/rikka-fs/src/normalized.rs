use std::path::{Component, Path, PathBuf};

/// `path` without `.` and with each `..` taking away the folder before it, by its text alone:
/// nothing is read, so a symbolic link counts as the folder it is named as.
#[must_use]
pub fn normalized(path: &Path) -> PathBuf {
    let mut normalized = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir if normalized.file_name().is_some() => {
                normalized.pop();
            }
            Component::ParentDir if normalized.has_root() => {}
            part => normalized.push(part),
        }
    }
    normalized
}
