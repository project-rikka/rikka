use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    File(#[from] rikka_file_format::Error),
    #[error(transparent)]
    Take(#[from] animator_motion::Error),
    #[error(transparent)]
    Look(#[from] animator_look::Error),
    #[error(transparent)]
    Fluid(#[from] animator_fluid::Error),
    #[error(transparent)]
    Wind(#[from] animator_wind::Error),
    #[error(transparent)]
    Prop(#[from] animator_prop::Error),
    #[error(transparent)]
    Sound(#[from] animator_sound::Error),
    #[error(transparent)]
    Garment(#[from] animator_garment::Error),
    #[error("cannot resolve the folder: {0}")]
    Folder(#[source] std::io::Error),
    #[error("invalid output size {width}×{height}")]
    InvalidOutput { width: u32, height: u32 },
    #[error("liquid {0} is out of range")]
    InvalidLiquid(&'static str),
    #[error("{0} needs either a model file or a built-in shape")]
    PropSource(String),
    #[error("the reference video's start or opacity is out of range")]
    InvalidReference,
    #[error("{0:?} already exists")]
    Taken(PathBuf),
    #[error("cannot copy {from:?} to {to:?}: {source}")]
    Copy {
        from: PathBuf,
        to: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
