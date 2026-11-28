#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the passphrase does not open this encrypted folder")]
    Refused,

    #[error("the passphrase needs at least {least} characters")]
    Short { least: usize },

    #[error("the encrypted folder's key file is damaged: {0}")]
    Keyfile(&'static str),

    #[error("the key does not belong to this encrypted folder")]
    Foreign,

    #[error("encrypted data was altered or belongs to another item")]
    Tampered,

    #[error("encrypted data is malformed: {0}")]
    Malformed(&'static str),

    #[error("the encrypted file ended early")]
    Truncated,

    #[error("the encrypted file holds more data than it declares")]
    Overlong,

    #[error("the file changed size while it was being encrypted")]
    Length,

    #[error(transparent)]
    Format(#[from] rikka_file_format::Error),

    #[error(transparent)]
    Decode(#[from] rikka_file_format::DecodeError),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
