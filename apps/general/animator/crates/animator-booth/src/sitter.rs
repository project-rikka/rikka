use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use animator_body::{Body, Faces};
use rikka_model::{Model, ModelFile};
use rikka_types::PixelSize;

use crate::error::BoothError;

#[derive(Clone, Debug)]
pub enum Sitter {
    Model(ModelFile),
    Stage(ModelFile),
    Accessory(ModelFile),
    Motion {
        motion: PathBuf,
        performer: Performer,
    },
    Camera(PathBuf),
}

#[derive(Clone)]
pub enum Performer {
    Figure {
        key: u64,
        model: Arc<Model>,
        body: Option<Arc<Body>>,
        faces: Arc<Faces>,
    },
    Mannequin,
}

impl std::fmt::Debug for Performer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Figure { key, body, .. } => f
                .debug_struct("Figure")
                .field("key", key)
                .field("humanoid", &body.is_some())
                .finish_non_exhaustive(),
            Self::Mannequin => f.write_str("Mannequin"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Order {
    pub sitter: Sitter,
    pub size: PixelSize,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Stamp {
    file: ModelFile,
    size: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    pub(crate) fn of(path: &Path) -> Result<Self, BoothError> {
        Self::of_file(&ModelFile::new(path))
    }

    pub(crate) fn of_file(file: &ModelFile) -> Result<Self, BoothError> {
        let metadata = std::fs::metadata(file.path()).map_err(BoothError::Read)?;
        Ok(Self {
            file: file.clone(),
            size: metadata.len(),
            modified: metadata.modified().ok(),
        })
    }

    pub(crate) fn path(&self) -> &Path {
        self.file.path()
    }

    pub(crate) fn file(&self) -> &ModelFile {
        &self.file
    }

    pub(crate) fn size(&self) -> u64 {
        self.size
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ModelKey {
    File(Stamp),
    Figure(u64),
    Mannequin,
}

#[derive(Clone, Debug)]
pub(crate) enum Source {
    Model(Arc<Model>),
    File(Stamp),
}
