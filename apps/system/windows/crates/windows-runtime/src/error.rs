use std::io;
use std::path::{Path, PathBuf};

use windows_vdf::ManifestError;

use crate::runtime::RuntimeId;
use crate::version::RuntimeVersion;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to find the data folder: {0}")]
    Dirs(#[from] rikka_dirs::Error),
    #[error("failed to fetch {url}: {source}")]
    Fetch {
        url: String,
        #[source]
        source: rikka_net::Error,
    },
    #[error("{}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to extract {}: {source}", path.display())]
    Extract {
        path: PathBuf,
        #[source]
        source: rikka_archive::Error,
    },
    #[error("invalid {}: {source}", path.display())]
    Manifest {
        path: PathBuf,
        #[source]
        source: ManifestError,
    },
    #[error("{} is not a Steam Linux Runtime: {defect}", path.display())]
    NotRuntime { path: PathBuf, defect: Defect },
    #[error("invalid runtime version \"{0}\"")]
    InvalidVersion(String),
    #[error("no known runtime has app id {0}")]
    UnknownAppId(u32),
    #[error("{url} lists no checksum for {archive}")]
    MissingChecksum { url: String, archive: String },
    #[error("invalid checksum \"{digest}\" for {archive}")]
    InvalidChecksum { archive: String, digest: String },
    #[error("downloaded runtime is {found}, expected {expected}")]
    VersionMismatch {
        expected: RuntimeVersion,
        found: RuntimeVersion,
    },
    #[error("{} is not installed", .0.name())]
    NotInstalled(RuntimeId),
    #[error("installation cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Defect {
    #[error("{0} top-level entries instead of one runtime folder")]
    TopLevel(usize),
    #[error("the top-level entry is not a folder")]
    NotFolder,
    #[error("VERSIONS.txt is missing")]
    MissingVersions,
    #[error("VERSIONS.txt names no depot version")]
    MissingDepotVersion,
    #[error("toolmanifest.vdf is missing")]
    MissingManifest,
    #[error("the entry point is missing")]
    MissingEntryPoint,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<windows_files::Error> for Error {
    fn from(error: windows_files::Error) -> Error {
        Error::Io {
            path: error.path,
            source: error.source,
        }
    }
}

impl Error {
    pub(crate) fn io(path: &Path) -> impl FnOnce(io::Error) -> Error + '_ {
        move |source| Error::Io {
            path: path.to_owned(),
            source,
        }
    }

    pub(crate) fn fetch(url: &str) -> impl FnOnce(rikka_net::Error) -> Error + '_ {
        move |source| {
            if source.is_cancelled() {
                return Error::Cancelled;
            }
            Error::Fetch {
                url: url.to_owned(),
                source,
            }
        }
    }

    pub(crate) fn not_runtime(path: &Path, defect: Defect) -> Error {
        Error::NotRuntime {
            path: path.to_owned(),
            defect,
        }
    }
}
