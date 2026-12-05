use std::io;
use std::path::{Path, PathBuf};

use windows_vdf::ManifestError;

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
    #[error("invalid release listing from {url}: {source}")]
    Listing {
        url: String,
        #[source]
        source: serde_json::Error,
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
    #[error("{} is not a Proton tool: {defect}", path.display())]
    NotTool { path: PathBuf, defect: Defect },
    #[error("invalid runner name \"{0}\"")]
    InvalidName(String),
    #[error("{0} is already installed")]
    AlreadyInstalled(String),
    #[error("{0} is not installed")]
    NotInstalled(String),
    #[error("{tag} has no checksum and was not accepted unverified")]
    Unverified { tag: String },
    #[error("{url} lists no checksum for {asset}")]
    MissingChecksum { url: String, asset: String },
    #[error("invalid checksum \"{digest}\" for {asset}")]
    InvalidChecksum { asset: String, digest: String },
    #[error("installation cancelled")]
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Defect {
    #[error("{0} top-level entries instead of one tool folder")]
    TopLevel(usize),
    #[error("the top-level entry is not a folder")]
    NotFolder,
    #[error("toolmanifest.vdf is missing")]
    MissingManifest,
    #[error("the proton script is missing")]
    MissingProton,
    #[error("the proton script is not executable")]
    ProtonNotExecutable,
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

    pub(crate) fn not_tool(path: &Path, defect: Defect) -> Error {
        Error::NotTool {
            path: path.to_owned(),
            defect,
        }
    }
}
