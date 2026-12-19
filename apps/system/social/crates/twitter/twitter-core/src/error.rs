use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("X unreachable: {0}")]
    Unreachable(String),

    #[error("signed out by X: {0}")]
    SignedOut(String),

    #[error("rate limited by X for {0:?}")]
    Throttled(Duration),

    #[error("forbidden by X: {0}")]
    Denied(String),

    #[error("{0} was not found")]
    Missing(String),

    #[error("X refused the request ({code}): {message}")]
    Refused { code: u32, message: String },

    #[error("unexpected X response: {0}")]
    Unreadable(String),

    #[error("the keyring is locked")]
    Locked,

    #[error("the chat passcode is wrong; {guesses_remaining} guesses remain")]
    WrongPasscode { guesses_remaining: u16 },

    #[error("cannot save account: {0}")]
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

impl From<rikka_account_book::Error> for Error {
    fn from(error: rikka_account_book::Error) -> Error {
        Error::Storage(error.to_string())
    }
}
