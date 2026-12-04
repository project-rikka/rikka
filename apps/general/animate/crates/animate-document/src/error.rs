use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    File(#[from] rikka_file_format::Error),
    #[error(transparent)]
    Take(#[from] animate_motion::Error),
    #[error(transparent)]
    Look(#[from] animate_look::Error),
    #[error(transparent)]
    Fluid(#[from] animate_fluid::Error),
    #[error(transparent)]
    Wind(#[from] animate_wind::Error),
    #[error(transparent)]
    Prop(#[from] animate_prop::Error),
    #[error(transparent)]
    Sound(#[from] animate_sound::Error),
    #[error("cannot resolve the folder: {0}")]
    Folder(#[source] std::io::Error),
    #[error("invalid output size {width}×{height}")]
    InvalidOutput { width: u32, height: u32 },
    #[error("liquid {0} is out of range")]
    InvalidLiquid(&'static str),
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
