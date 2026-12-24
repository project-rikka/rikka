use rikka_rk3d::{ElementRef, Key};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no part shows the material")]
    Unused,

    #[error("the part {part} has no UV map{}", .uv.as_ref().map(|uv| format!(" \"{uv}\"")).unwrap_or_default())]
    NoUv { part: String, uv: Option<Key> },

    #[error("no part that shows the material has a region \"{0}\"")]
    NoRegion(Key),

    #[error("the painting has no node \"{0}\", or the node reads itself")]
    BrokenNode(Key),

    #[error("a painting holds at most {most} nodes, not {given}")]
    TooManyNodes { most: usize, given: usize },

    #[error("a painting tells at most {most} {what} apart, not {given}")]
    TooMany {
        what: &'static str,
        most: usize,
        given: usize,
    },

    #[error("the image {image} is missing or unreadable: {reason}")]
    BadImage { image: ElementRef, reason: String },

    #[error("the painting could not be written down: {0}")]
    Encode(#[from] serde_json::Error),

    #[error(transparent)]
    Gpu(#[from] rikka_gpu::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
