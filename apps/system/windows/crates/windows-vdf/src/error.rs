#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("line {line}, column {column}: {kind}")]
pub struct Error {
    pub line: u32,
    pub column: u32,
    pub kind: ErrorKind,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ErrorKind {
    #[error("unterminated string")]
    UnterminatedString,
    #[error("unmatched '}}'")]
    UnmatchedClose,
    #[error("unclosed '{{'")]
    UnclosedObject,
    #[error("object without a key")]
    MissingKey,
    #[error("key \"{0}\" has no value")]
    MissingValue(String),
    #[error("conditionals are not supported")]
    Conditional,
    #[error("objects nested deeper than {0} levels")]
    TooDeep(usize),
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ManifestError {
    #[error(transparent)]
    Syntax(#[from] Error),
    #[error("missing \"{0}\"")]
    Missing(&'static str),
    #[error("invalid \"{key}\": \"{value}\"")]
    Invalid { key: &'static str, value: String },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
