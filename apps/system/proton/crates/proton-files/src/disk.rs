use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use rikka_dirs::UserDirs;
use rikka_format::{numbered_names, safe_file_name};

use crate::error::{Error, Result};

const FALLBACK: &str = "file";

#[must_use]
pub fn downloads() -> PathBuf {
    UserDirs::load().downloads()
}

pub fn save_download(name: &str, bytes: &[u8]) -> Result<PathBuf> {
    let into = downloads();
    std::fs::create_dir_all(&into).map_err(failed(&into))?;

    let name = safe_file_name(name).unwrap_or_else(|| FALLBACK.to_owned());
    let candidates = numbered_names(&name).map(|candidate| into.join(candidate));
    let (path, mut file) = rikka_fs::create_unused(candidates).map_err(failed(&into))?;
    if let Err(source) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(std::fs::remove_file(&path));
        return Err(failed(&path)(source));
    }

    Ok(path)
}

fn failed(path: &Path) -> impl FnOnce(io::Error) -> Error {
    let path = path.display().to_string();
    move |source| Error::File { path, source }
}
