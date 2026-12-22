use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("Chromium engine not installed")]
    NotInstalled,
    #[error("unusable profile directory {path}: {source}")]
    Profile { path: PathBuf, source: io::Error },
    #[error("failed to start Chromium engine: {0}")]
    Spawn(io::Error),
    #[error("engine exited")]
    EngineExited,
    #[error("page closed")]
    Closed,
    #[error("engine rejected the request: {0}")]
    Rejected(String),
    #[error("unexpected engine reply: {0}")]
    Malformed(String),
    #[error("failed to write the document: {0}")]
    Write(io::Error),
    #[error("{0} is not an absolute path")]
    RelativePath(PathBuf),
    #[error("failed to share data with the engine: {0}")]
    Memory(io::Error),
    #[error("time precedes the Unix epoch")]
    BeforeEpoch,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
