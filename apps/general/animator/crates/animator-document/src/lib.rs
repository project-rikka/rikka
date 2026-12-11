mod error;
mod motion;
mod paths;
mod prop;
mod scene;

pub use error::{Error, Result};
pub use motion::Motion;
pub use prop::PropRecord;
pub use scene::{
    Collect, Collection, FigureRecord, FileCopy, FileKind, OutputSize, PlacedCamera, PlacedProp,
    Reference, ReferenceVideo, Scene, SceneSettings,
};
