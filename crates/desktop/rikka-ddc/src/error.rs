use std::io;
use std::path::PathBuf;

use rustix::io::Errno;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("failed to open {path}: {source}", path = path.display())]
    Open { path: PathBuf, source: io::Error },
    #[error("i2c transfer failed: {0}")]
    Transfer(io::Error),
    #[error("no display answers on the bus")]
    Unanswered,
    #[error("display sent a corrupt reply")]
    Corrupt,
    #[error("display is busy")]
    Busy,
    #[error("display does not support VCP feature {0:#04x}")]
    Unsupported(u8),
}

impl Error {
    pub(crate) fn transfer(error: io::Error) -> Error {
        let unanswered = [Errno::NXIO, Errno::REMOTEIO]
            .iter()
            .any(|errno| error.raw_os_error() == Some(errno.raw_os_error()));
        match unanswered {
            true => Error::Unanswered,
            false => Error::Transfer(error),
        }
    }

    pub(crate) fn is_transient(&self) -> bool {
        matches!(self, Error::Transfer(_) | Error::Corrupt | Error::Busy)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
