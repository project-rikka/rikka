//! What to do with a SQLite database that is damaged.
//!
//! In write-ahead mode a database is more than its file: the log and its index lie beside it, and
//! one that stays behind would be applied to the next database of that name.

use std::io;
use std::path::{Path, PathBuf};

use rusqlite::ErrorCode;

const LOGS: [&str; 2] = ["-wal", "-shm"];

/// Whether `error` says that the file is damaged or no database at all.
#[must_use]
pub fn is_corrupt(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
    )
}

/// Keeps the closed database at `path` beside its place as [`rikka_fs::set_aside`] does, logs
/// included.
pub fn set_aside(path: &Path) -> io::Result<Option<PathBuf>> {
    rikka_fs::set_aside(path, &LOGS)
}

/// Deletes the closed database at `path` with its logs. One that is not there is no error.
pub fn remove(path: &Path) -> io::Result<()> {
    for suffix in std::iter::once("").chain(LOGS) {
        let mut file = path.as_os_str().to_owned();
        file.push(suffix);
        match std::fs::remove_file(file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(())
}
