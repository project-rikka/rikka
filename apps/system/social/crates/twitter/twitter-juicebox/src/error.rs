#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("the passcode is wrong; {guesses_remaining} guesses remain")]
    WrongPin { guesses_remaining: u16 },

    #[error("no keys are stored for this account")]
    NotRegistered,

    #[error("the key realms refused the session token")]
    InvalidAuth,

    #[error("the key realms require a newer protocol version")]
    UpgradeRequired,

    #[error("the key realms are rate limiting requests")]
    RateLimited,

    #[error("the key realms are unreachable: {0}")]
    Unreachable(String),

    #[error("malformed key realm data: {0}")]
    Malformed(&'static str),

    #[error("key realm cryptography failed: {0}")]
    Crypto(&'static str),

    #[error("the key realm configuration is invalid: {0}")]
    Configuration(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    pub(crate) fn rank(&self) -> u8 {
        match self {
            Error::WrongPin { .. } => 0,
            Error::NotRegistered => 1,
            Error::InvalidAuth => 2,
            Error::UpgradeRequired => 3,
            Error::RateLimited => 4,
            Error::Crypto(_) | Error::Malformed(_) | Error::Configuration(_) => 5,
            Error::Unreachable(_) => 6,
        }
    }
}
