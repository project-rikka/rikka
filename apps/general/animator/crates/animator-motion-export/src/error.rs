use crate::format::Reason;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the subject has no motion to export")]
    NoMotion,
    #[error("{format} cannot hold this subject: {reason}")]
    Unsupported {
        format: &'static str,
        reason: Reason,
    },
    #[error("cannot evaluate the look")]
    Look(#[from] animator_look::Error),
    #[error("cannot write the motion")]
    Model(#[from] rikka_model::Error),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
