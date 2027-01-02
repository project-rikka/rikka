/// Why a file is not taken as signed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("not signed")]
    NotSigned,
    #[error("no image of a program")]
    NoImage,
    #[error("signature is damaged")]
    Damaged,
    #[error("changed after it was signed")]
    Changed,
    #[error("signature does not fit its certificate")]
    WrongSignature,
    #[error("certificates lead to no root of Microsoft")]
    NotTrusted,
    #[error("certificate is not for this kind of file")]
    WrongPurpose,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
