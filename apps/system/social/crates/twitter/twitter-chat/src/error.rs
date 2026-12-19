#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("malformed chat data: {0}")]
    Malformed(&'static str),

    #[error("chat decryption failed: {0}")]
    Undecryptable(&'static str),

    #[error("invalid chat key: {0}")]
    InvalidKey(&'static str),

    #[error("no conversation key for version {0}")]
    MissingKey(String),

    #[error("chat signature does not verify")]
    BadSignature,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
