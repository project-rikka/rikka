use std::path::PathBuf;

use crate::requirement::Requirement;
use crate::version::Version;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to download {url}: {source}")]
    Download {
        url: String,
        #[source]
        source: rikka_net::Error,
    },
    #[error("failed to access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("the release manifest is not valid: {0}")]
    Manifest(String),
    #[error("{path} is not a valid client record: {source}")]
    Record {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("{name} is {found} bytes, but the release lists {expected}")]
    Size {
        name: String,
        expected: u64,
        found: u64,
    },
    #[error("the archive {path} is damaged: {source}")]
    Archive {
        path: PathBuf,
        #[source]
        source: zip::result::ZipError,
    },
    #[error("the archive {path} holds {entry}, which is not a plain file inside it")]
    UnsafeEntry { path: PathBuf, entry: String },
    #[error("Rikka Client {version} holds no {library}")]
    NoLibrary { version: Version, library: String },
    #[error("Rikka Client {version} has no build for {platform}")]
    NoPlatform { version: Version, platform: String },
    #[error("Rikka Client {version} needs {}, which this system lacks", listed(.unmet))]
    Unmet {
        version: Version,
        unmet: Vec<Requirement>,
    },
    #[error("{0} has no folder to update")]
    NoFolder(PathBuf),
    #[error("Rikka Client is not installed, and its latest release could not be read")]
    NoClient,
    #[error("the update was cancelled")]
    Cancelled,
}

impl Error {
    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Error {
        let path = path.into();
        move |source| Error::Io { path, source }
    }

    pub(crate) fn download(url: &str) -> impl FnOnce(rikka_net::Error) -> Error {
        let url = url.to_owned();
        move |source| match source.is_cancelled() {
            true => Error::Cancelled,
            false => Error::Download { url, source },
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

fn listed(requires: &[Requirement]) -> String {
    let names: Vec<String> = requires.iter().map(Requirement::to_string).collect();
    names.join(", ")
}
