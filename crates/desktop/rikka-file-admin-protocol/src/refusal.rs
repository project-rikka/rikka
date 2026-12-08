use std::io;
use std::path::PathBuf;

use rikka_file_operations::{Action, Error, Kind};
use zbus::DBusError;

#[derive(Debug, DBusError)]
#[zbus(prefix = "os.rikka.FileAdmin1")]
pub enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    NotFound(String),
    Denied(String),
    Exists(String),
    NotFolder(String),
    NotFile(String),
    NotEmpty(String),
    NoSpace(String),
    BadName(String),
    Unsupported(String),
    Unauthorized(String),
    Invalid(String),
    Failed(String),
}

impl Refusal {
    #[must_use]
    pub fn of(error: Error<PathBuf>) -> Self {
        let place = |at: &PathBuf| at.display().to_string();
        match error {
            Error::NotFound { at } => Self::NotFound(place(&at)),
            Error::Denied { at } => Self::Denied(place(&at)),
            Error::Exists { at } => Self::Exists(place(&at)),
            Error::WrongKind {
                at,
                expected: Kind::Folder,
            } => Self::NotFolder(place(&at)),
            Error::WrongKind {
                at,
                expected: Kind::File,
            } => Self::NotFile(place(&at)),
            Error::NotEmpty { at } => Self::NotEmpty(place(&at)),
            Error::NoSpace { at } => Self::NoSpace(place(&at)),
            Error::BadName { name } => Self::BadName(name),
            Error::Unsupported { action, .. } => Self::Unsupported(action.as_str().to_owned()),
            Error::Other { message, .. } => Self::Failed(message),
            other => Self::Failed(other.to_string()),
        }
    }

    #[must_use]
    pub fn located(self, at: PathBuf) -> Error<PathBuf> {
        match self {
            Self::NotFound(_) => Error::NotFound { at },
            Self::Denied(_) | Self::Unauthorized(_) => Error::Denied { at },
            Self::Exists(_) => Error::Exists { at },
            Self::NotFolder(_) => Error::WrongKind {
                at,
                expected: Kind::Folder,
            },
            Self::NotFile(_) => Error::WrongKind {
                at,
                expected: Kind::File,
            },
            Self::NotEmpty(_) => Error::NotEmpty { at },
            Self::NoSpace(_) => Error::NoSpace { at },
            Self::BadName(name) => Error::BadName { name },
            Self::Unsupported(action) => Error::Unsupported {
                at,
                action: Action::from_name(&action).unwrap_or(Action::Anything),
            },
            Self::Invalid(message) | Self::Failed(message) => Error::Other { at, message },
            Self::ZBus(error) => Error::Other {
                at,
                message: error.to_string(),
            },
        }
    }
}

impl From<Refusal> for io::Error {
    fn from(refusal: Refusal) -> Self {
        let kind = match &refusal {
            Refusal::NotFound(_) => io::ErrorKind::NotFound,
            Refusal::Denied(_) | Refusal::Unauthorized(_) => io::ErrorKind::PermissionDenied,
            Refusal::Exists(_) => io::ErrorKind::AlreadyExists,
            Refusal::NotFolder(_) => io::ErrorKind::NotADirectory,
            Refusal::NotFile(_) => io::ErrorKind::IsADirectory,
            Refusal::NotEmpty(_) => io::ErrorKind::DirectoryNotEmpty,
            Refusal::NoSpace(_) => io::ErrorKind::StorageFull,
            Refusal::BadName(_) | Refusal::Invalid(_) => io::ErrorKind::InvalidInput,
            Refusal::Unsupported(_) => io::ErrorKind::Unsupported,
            Refusal::Failed(_) | Refusal::ZBus(_) => io::ErrorKind::Other,
        };
        match refusal {
            Refusal::Failed(message) | Refusal::Invalid(message) => io::Error::new(kind, message),
            Refusal::ZBus(error) => io::Error::new(kind, error),
            _ => io::Error::from(kind),
        }
    }
}
