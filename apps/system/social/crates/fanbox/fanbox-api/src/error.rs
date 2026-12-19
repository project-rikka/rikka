#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("FANBOX unreachable: {0}")]
    Unreachable(String),

    #[error("signed out of FANBOX")]
    SignedOut,

    #[error("FANBOX blocked this request")]
    Blocked,

    #[error("{0} was not found")]
    Missing(String),

    #[error("FANBOX refused the request ({status}): {message}")]
    Refused { status: u16, message: String },

    #[error("unexpected FANBOX response: {0}")]
    Unreadable(String),

    #[error("cannot save: {0}")]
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
        matches!(self, Error::SignedOut)
    }

    #[must_use]
    pub fn from_status(status: u16, body: &str) -> Error {
        let message = serde_json::from_str::<serde_json::Value>(body)
            .ok()
            .and_then(|value| value.get("error")?.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("HTTP {status}"));
        match status {
            401 => Error::SignedOut,
            403 if !body.trim_start().starts_with('{') => Error::Blocked,
            404 => Error::Missing(message),
            _ => Error::Refused { status, message },
        }
    }
}
