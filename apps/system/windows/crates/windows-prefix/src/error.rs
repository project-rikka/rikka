use std::io;
use std::path::PathBuf;

use crate::id::PrefixId;
use crate::metadata::{DriveLetter, UserFolder};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to locate the data folder: {0}")]
    Dirs(#[from] rikka_dirs::Error),

    #[error("invalid prefix id `{0}`")]
    InvalidId(String),

    #[error("prefix `{0}` does not exist")]
    NotFound(PrefixId),

    #[error("prefix `{0}` is in use")]
    Busy(PrefixId),

    #[error("prefix folder {} is a symbolic link", path.display())]
    SymlinkedPrefix { path: PathBuf },

    #[error("prefix `{0}` has not been initialized")]
    NotInitialized(PrefixId),

    #[error("prefix name is empty")]
    EmptyName,

    #[error("invalid drive letter `{0}`")]
    InvalidDriveLetter(char),

    #[error("drive {0} is granted twice")]
    DuplicateDrive(DriveLetter),

    #[error("{0:?} is granted twice")]
    DuplicateFolder(UserFolder),

    #[error("granted folder {} is not an absolute path", path.display())]
    RelativeGrant { path: PathBuf },

    #[error("{} holds files and cannot become a link", path.display())]
    OccupiedFolder { path: PathBuf },

    #[error("{} is not a drive link", path.display())]
    OccupiedDrive { path: PathBuf },

    #[error("invalid dll name `{0}`")]
    InvalidDllName(String),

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
    Registry(#[from] windows_registry::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<windows_files::Error> for Error {
    fn from(error: windows_files::Error) -> Error {
        Error::Io {
            action: "lock",
            path: error.path,
            source: error.source,
        }
    }
}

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
