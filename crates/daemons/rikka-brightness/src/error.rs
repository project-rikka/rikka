use std::io;
use std::path::PathBuf;

use rikka_bus::Fault;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error(transparent)]
    Bus(#[from] Fault),
    #[error(transparent)]
    Ddc(#[from] rikka_ddc::Error),
    #[error("failed to read {path}: {source}", path = path.display())]
    Unreadable { path: PathBuf, source: io::Error },
    #[error("{path} holds no brightness", path = path.display())]
    Malformed { path: PathBuf },
    #[error("no display {0}")]
    Unknown(String),
    #[error("no keyboard backlight")]
    NoKeyboard,
}

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;
