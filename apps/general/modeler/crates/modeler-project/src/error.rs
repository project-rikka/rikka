use std::path::PathBuf;

use rikka_rk3d::{Owner, PartRef, PatchError};

use crate::journal::VersionId;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Document(#[from] rikka_rk3d::Error),
    #[error("failed to keep the history in {path}: {source}")]
    Store {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the history is damaged: {0}")]
    Damaged(String),
    #[error("the model is open in another window")]
    InUse,
    #[error("the model has no file yet; give a path")]
    NoFile,
    #[error("the history has no entry {0}")]
    NoEntry(VersionId),
    #[error("nothing came before entry {0}")]
    NothingBefore(VersionId),
    #[error("later changes build on it: {0}")]
    BuiltUpon(#[from] PatchError),
    #[error("entry {0} has no part {1}")]
    NoPart(VersionId, PartRef),
    #[error("there is no outfit \"{}\" any more", .0.as_str())]
    NoOwner(Owner),
    #[error("the picture cannot be read: {0}")]
    Picture(#[from] rikka_image::Error),
    #[error("{0}")]
    Placement(&'static str),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
