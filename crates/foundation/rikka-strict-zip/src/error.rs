/// Why an archive cannot be read or written.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error("not a ZIP archive with a plain end record")]
    NoEndRecord,
    #[error("archive does not start with the media type {expected}")]
    MediaType { expected: String },
    #[error("archive directory is malformed: {0}")]
    Directory(&'static str),
    #[error("entry \"{name}\" is malformed: {reason}")]
    Entry { name: String, reason: &'static str },
    #[error("archive holds {actual} bytes of {allowed} allowed")]
    TooLarge { actual: u64, allowed: u64 },
    #[error("archive holds {actual} entries of {allowed} allowed")]
    TooManyEntries { actual: usize, allowed: usize },
}

impl Error {
    pub(crate) fn entry(name: &str, reason: &'static str) -> Error {
        Error::Entry {
            name: name.to_owned(),
            reason,
        }
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
