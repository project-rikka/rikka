use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database is not valid UTF-8")]
    NotUtf8,

    #[error("unterminated quoted field starting on line {line}")]
    UnterminatedQuote { line: usize },

    #[error("database has no {0} column")]
    MissingColumn(&'static str),

    #[error("database has no usable records")]
    Empty,

    #[error("invalid umu id `{0}`")]
    InvalidUmuId(String),

    #[error("failed to locate the cache folder")]
    Folders(#[from] rikka_dirs::Error),

    #[error("failed to access `{path}`")]
    Cache {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("failed to download the database")]
    Download(#[from] rikka_net::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
