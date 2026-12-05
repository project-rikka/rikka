#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("invalid resolution {width}x{height}")]
    Resolution { width: u32, height: u32 },
    #[error("sharpness {0} is outside 0..=20")]
    Sharpness(u8),
    #[error("frame limit {0} is outside 1..=1000")]
    FrameLimit(u32),
    #[error("invalid environment variable name \"{0}\"")]
    VariableName(String),
    #[error("environment variable {0} is managed by the launch settings")]
    ManagedVariable(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
