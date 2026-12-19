#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("bilibili unreachable: {0}")]
    Unreachable(String),

    #[error("signed out of bilibili")]
    SignedOut,

    #[error("bilibili asks to verify this device ({0})")]
    Risk(i64),

    #[error("{0} was not found")]
    Missing(String),

    #[error("bilibili refused the request ({code}): {message}")]
    Refused { code: i64, message: String },

    #[error("unexpected bilibili response: {0}")]
    Unreadable(String),

    #[error("the keyring is locked")]
    Locked,

    #[error("cannot save the account: {0}")]
    Storage(String),

    #[error("cancelled")]
    Cancelled,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

const SIGNED_OUT: i64 = -101;
const CSRF_FAILED: i64 = -111;
const MISSING: i64 = -404;
const NOTHING: i64 = 62002;
const DELETED: i64 = 62004;
const RISK: [i64; 3] = [-352, -412, -403];

impl Error {
    pub fn unreachable(error: impl std::fmt::Display) -> Error {
        Error::Unreachable(error.to_string())
    }

    pub fn unreadable(error: impl std::fmt::Display) -> Error {
        Error::Unreadable(error.to_string())
    }

    #[must_use]
    pub fn from_code(code: i64, message: &str) -> Error {
        match code {
            SIGNED_OUT | CSRF_FAILED => Error::SignedOut,
            MISSING | NOTHING | DELETED => Error::Missing(message.to_owned()),
            code if RISK.contains(&code) => Error::Risk(code),
            code => Error::Refused {
                code,
                message: message.to_owned(),
            },
        }
    }

    #[must_use]
    pub fn is_signed_out(&self) -> bool {
        matches!(self, Error::SignedOut)
    }

    #[must_use]
    pub fn code(&self) -> Option<i64> {
        match self {
            Error::Refused { code, .. } | Error::Risk(code) => Some(*code),
            _ => None,
        }
    }
}
