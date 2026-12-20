use std::path::{Path, PathBuf};

use rikka_dirs::{UserDir, UserDirs};

use crate::error::{Error, Result};

const MAX_ALIKE: usize = 99;

pub(crate) fn folder(named: Option<&Path>, under: UserDir, own: &str) -> Result<PathBuf> {
    if let Some(named) = named {
        return Ok(named.to_path_buf());
    }
    Ok(UserDirs::load()
        .path(under)
        .or_else(|| Some(rikka_dirs::home()?.to_path_buf()))
        .ok_or(Error::Nowhere)?
        .join(own))
}

pub(crate) fn ensure(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).map_err(Error::NoFolder)
}

pub(crate) fn create(folder: &Path, what: &str, extension: &str) -> Result<PathBuf> {
    ensure(folder)?;
    let name = named(what, extension);
    let candidates = rikka_format::numbered_names(&name)
        .take(MAX_ALIKE)
        .map(|name| folder.join(name));
    let (file, _created) = rikka_fs::create_unused(candidates).map_err(Error::NoName)?;
    Ok(file)
}

#[must_use]
pub(crate) fn suggested(folder: &Path, what: &str, extension: &str) -> PathBuf {
    let name = rikka_format::unique_name(&named(what, extension), |candidate| {
        folder.join(candidate).exists()
    });
    folder.join(name)
}

pub(crate) fn discard(file: &Path) {
    if let Err(error) = std::fs::remove_file(file) {
        tracing::debug!(%error, file = %file.display(), "failed to remove an unfinished capture");
    }
}

fn named(what: &str, extension: &str) -> String {
    let when = jiff::ZonedDateTime::now().strftime("%Y-%m-%d %H-%M-%S");
    format!("{what} {when}.{extension}")
}
