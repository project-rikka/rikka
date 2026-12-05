use std::io;
use std::path::{Path, PathBuf};

use crate::catalog::Defect;
use crate::executor::ExecutorError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to locate the cache folder: {0}")]
    Dirs(#[from] rikka_dirs::Error),

    #[error("unknown dependency `{0}`")]
    UnknownDependency(String),

    #[error("`{dependency}` conflicts with `{conflicting}`")]
    Conflict {
        dependency: &'static str,
        conflicting: &'static str,
    },

    #[error("`{0}` requires itself through its requirements")]
    Cycle(&'static str),

    #[error("invalid catalog entry `{dependency}`: {defect}")]
    InvalidCatalog {
        dependency: &'static str,
        defect: Defect,
    },

    #[error("failed to download {url}: {source}")]
    Fetch {
        url: &'static str,
        #[source]
        source: rikka_net::Error,
    },

    #[error("{url} is {actual} bytes instead of {expected}")]
    UnexpectedSize {
        url: &'static str,
        expected: u64,
        actual: u64,
    },

    #[error("failed to read archive {}: {source}", path.display())]
    Archive {
        path: PathBuf,
        #[source]
        source: rikka_archive::Error,
    },

    #[error("{file} holds nothing matching `{pattern}`")]
    MissingMember {
        file: &'static str,
        pattern: &'static str,
    },

    #[error("{} is not a readable font", path.display())]
    UnreadableFont { path: PathBuf },

    #[error("failed to run {program}: {source}")]
    Execution {
        program: String,
        #[source]
        source: ExecutorError,
    },

    #[error("{program} failed with exit code {code}")]
    Failed { program: String, code: u32 },

    #[error("failed to shut the prefix down: {0}")]
    ShutDown(#[source] ExecutorError),

    #[error("failed to {action} {}: {source}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error(transparent)]
    Prefix(#[from] windows_prefix::Error),

    #[error(transparent)]
    Registry(#[from] windows_registry::Error),

    #[error(transparent)]
    File(#[from] rikka_file_format::Error),

    #[error("installation cancelled")]
    Cancelled,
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

pub(crate) fn io<'a>(action: &'static str, path: &'a Path) -> impl FnOnce(io::Error) -> Error + 'a {
    move |source| Error::Io {
        action,
        path: path.to_owned(),
        source,
    }
}

pub(crate) fn archive(path: &Path) -> impl FnOnce(rikka_archive::Error) -> Error + '_ {
    move |source| match source {
        rikka_archive::Error::Cancelled => Error::Cancelled,
        source => Error::Archive {
            path: path.to_owned(),
            source,
        },
    }
}
