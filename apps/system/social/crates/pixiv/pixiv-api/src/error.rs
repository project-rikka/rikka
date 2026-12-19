use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("pixiv unreachable: {0}")]
    Unreachable(String),

    #[error("signed out by pixiv: {0}")]
    SignedOut(String),

    #[error("rate limited by pixiv for {0:?}")]
    Throttled(Duration),

    #[error("{0} was not found")]
    Missing(String),

    #[error("pixiv refused the request ({status}): {message}")]
    Refused { status: u16, message: String },

    #[error("unexpected pixiv response: {0}")]
    Unreadable(String),

    #[error("the keyring is locked")]
    Locked,

    #[error("cannot save the account: {0}")]
    Storage(String),

    #[error("cancelled")]
    Cancelled,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub fn unreachable(error: impl std::fmt::Display) -> Error {
        Error::Unreachable(error.to_string())
    }

    pub fn unreadable(error: impl std::fmt::Display) -> Error {
        Error::Unreadable(error.to_string())
    }

    #[must_use]
    pub fn is_signed_out(&self) -> bool {
        matches!(self, Error::SignedOut(_))
    }
}
