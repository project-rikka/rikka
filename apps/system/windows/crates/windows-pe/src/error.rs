#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("not a PE image: the DOS header is missing")]
    NotPe,
    #[error("the {what} ends early")]
    Truncated { what: &'static str },
    #[error("the PE signature is missing")]
    PeSignature,
    #[error("unsupported optional header magic {magic:#x}")]
    OptionalHeader { magic: u16 },
    #[error("{count} sections is more than a PE image holds")]
    Sections { count: u16 },
    #[error("the resource directory points outside the image")]
    ResourceBounds,
    #[error("the resource directory holds too many entries")]
    ResourceCount,
    #[error("the version resource is damaged")]
    VersionInfo,
    #[error("the icon group holds no readable icon")]
    IconGroupEmpty,
    #[error("the icon image is damaged")]
    IconImage,
    #[error("icon bit depth {0} is not supported")]
    IconBitDepth(u16),
    #[error("icon size {width}x{height} is not supported")]
    IconSize { width: u32, height: u32 },
    #[error("failed to decode the embedded PNG icon: {0}")]
    IconPng(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
