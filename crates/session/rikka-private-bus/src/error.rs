use std::io;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no {0} on PATH")]
    Missing(&'static str),

    #[error("no session bus to reach the keyring on")]
    NoSessionBus,

    #[error("failed to bind {}: {source}", path.display())]
    Bind {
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

    #[error("failed to start dbus-daemon: {0}")]
    Spawn(#[source] io::Error),

    #[error("dbus-daemon printed no address: {0}")]
    NoAddress(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
