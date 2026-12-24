use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

use crate::rename::rename_new;

const UNREADABLE: &str = ".unreadable";

/// Renames a file its owner cannot read to `<file>.unreadable`, or `<file>.unreadable-2` and on
/// where earlier ones are kept, together with the companions named `<file><companion>`, so that a
/// new one can take its place without losing any. Returns where it went, or `None` when there was
/// no such file.
pub fn set_aside(path: &Path, companions: &[&str]) -> io::Result<Option<PathBuf>> {
    let unreadable = appended(path, UNREADABLE);
    let numbered = (2_u32..).map(|number| appended(&unreadable, &format!("-{number}")));
    for kept in std::iter::once(unreadable.clone()).chain(numbered) {
        let left_behind =
            |companion: &&str| std::fs::symlink_metadata(appended(&kept, companion)).is_ok();
        if companions.iter().any(left_behind) {
            continue;
        }
        match rename_new(path, &kept) {
            Ok(()) => {
                for companion in companions {
                    move_companion(&appended(path, companion), &appended(&kept, companion))?;
                }
                return Ok(Some(kept));
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

fn move_companion(from: &Path, to: &Path) -> io::Result<()> {
    match rename_new(from, to) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        moved => moved,
    }
}

fn appended(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    PathBuf::from(name)
}
