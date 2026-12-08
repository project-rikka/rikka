use std::io;

use rikka_file_admin_protocol::Refusal;

const UNKNOWN_SERVICE: &str = "org.freedesktop.DBus.Error.ServiceUnknown";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("administrator access was not granted")]
    Dismissed,
    #[error("administrator access is unavailable: {0}")]
    Unavailable(String),
    #[error("failed to open an administrator session: {0}")]
    Failed(String),
}

impl Error {
    pub(crate) fn opening(error: zbus::Error) -> Self {
        match Refusal::from(error) {
            Refusal::Unauthorized(_) => Self::Dismissed,
            Refusal::ZBus(zbus::Error::MethodError(name, _, _))
                if name.as_str() == UNKNOWN_SERVICE =>
            {
                Self::Unavailable(name.to_string())
            }
            other => Self::Failed(other.to_string()),
        }
    }
}

impl From<Error> for io::Error {
    fn from(error: Error) -> Self {
        let kind = match error {
            Error::Dismissed => io::ErrorKind::PermissionDenied,
            Error::Unavailable(_) => io::ErrorKind::Unsupported,
            Error::Failed(_) => io::ErrorKind::Other,
        };
        io::Error::new(kind, error)
    }
}
