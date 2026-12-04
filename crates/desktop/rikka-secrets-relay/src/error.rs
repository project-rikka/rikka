#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("org.freedesktop.secrets already has an owner on the relayed bus")]
    Taken,

    #[error(transparent)]
    Bus(#[from] zbus::Error),

    #[error(transparent)]
    Daemon(#[from] zbus::fdo::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
