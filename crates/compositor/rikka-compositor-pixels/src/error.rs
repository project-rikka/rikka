use rikka_compositor_types::Fourcc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("unsupported shm format {0:?}")]
    UnsupportedFormat(Fourcc),
    #[error("area lies outside the buffer")]
    OutOfBounds,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
