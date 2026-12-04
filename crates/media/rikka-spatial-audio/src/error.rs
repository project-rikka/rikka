use std::io;
use std::path::PathBuf;

use rikka_file_format::DecodeError;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid attenuation: {0}")]
    Attenuation(&'static str),

    #[error("invalid HRIR set: {0}")]
    HrirSet(&'static str),

    #[error("unsupported sample rate {0} Hz")]
    SampleRate(u32),

    #[error("failed to read {}: {source}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("malformed HRIR table: {0}")]
    Decode(#[from] DecodeError),

    #[error("the HRIR table {0} is not installed")]
    NotInstalled(&'static str),
}
