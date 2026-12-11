#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("an outfit entry names no material")]
    Unnamed,
    #[error("duplicate visibility key of {material} at frame {frame}")]
    Repeated { material: String, frame: u32 },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
