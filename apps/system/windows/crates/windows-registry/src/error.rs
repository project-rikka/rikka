use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a wine registry file")]
    NotHive,

    #[error("malformed registry line {line}: {reason}")]
    Malformed { line: usize, reason: &'static str },

    #[error("registry file does not say which key it is relative to")]
    MissingBase,

    #[error("not a registry import file")]
    NotRegFile,

    #[error("unsupported registry import version `{0}`")]
    UnsupportedVersion(String),

    #[error("invalid key deletion on import line {line}")]
    InvalidDeletion { line: usize },

    #[error("unknown root key `{0}`")]
    UnknownRootKey(String),

    #[error("root key `{0}` cannot be deleted")]
    RootDeletion(String),

    #[error("key `{0}` is outside the loaded registry files")]
    OutsideHives(String),

    #[error("failed to read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to write {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
