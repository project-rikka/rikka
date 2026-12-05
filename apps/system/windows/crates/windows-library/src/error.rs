use std::io;
use std::path::PathBuf;

use crate::id::AppId;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to locate the data folder: {0}")]
    Dirs(#[from] rikka_dirs::Error),

    #[error("the user data folder is unknown")]
    NoDataHome,

    #[error("invalid app id `{0}`")]
    InvalidId(String),

    #[error("app `{0}` does not exist")]
    NotFound(AppId),

    #[error("app `{0}` already exists")]
    Duplicate(AppId),

    #[error("app `{0}` must keep its id")]
    IdChanged(AppId),

    #[error("app name is empty")]
    EmptyName,

    #[error("`{0}` is not an absolute windows path")]
    NotWindowsPath(String),

    #[error("{} is not an absolute path", path.display())]
    RelativeHostPath { path: PathBuf },

    #[error("invalid launch settings: {0}")]
    Settings(#[from] windows_settings::Error),

    #[error("failed to {action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    File(#[from] rikka_file_format::Error),

    #[error(transparent)]
    Lock(#[from] windows_files::Error),

    #[error("failed to encode the icon: {0}")]
    Image(#[from] rikka_image::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

pub(crate) fn io(
    action: &'static str,
    path: impl Into<PathBuf>,
) -> impl FnOnce(io::Error) -> Error {
    move |source| Error::Io {
        action,
        path: path.into(),
        source,
    }
}
