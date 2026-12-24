mod body;
mod collect;
mod references;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use animator_cloth::FigurePhysics;
use animator_fluid::{Emitter, FluidSettings};
use animator_look::Look;
use animator_motion::{CameraMotion, Mode, Take};
use animator_prop::PropSource;
use animator_sound::Arrangement;
use animator_wind::WindMotion;
use rikka_file_format::JsonFormat;
use rikka_model_core::ModelFile;
use rikka_physics_tailor::ClothSettings;

use crate::error::{Error, Result};
use rikka_fs::{locate, relative_path};

use crate::paths::folder_of;
use crate::prop::PropRecord;

pub use collect::{Collect, Collection, FileCopy};
pub use references::{FileKind, Reference};

use body::{FileEntry, SceneBody};

const FORMAT: JsonFormat = JsonFormat::new("rikka-animate");

#[derive(Clone, Debug, PartialEq)]
pub struct FigureRecord {
    pub name: String,
    pub model: PathBuf,
    pub member: Option<String>,
    pub take: Take,
    pub cloth: ClothSettings,
    pub physics: FigurePhysics,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedProp {
    pub name: String,
    pub source: PropSource,
    pub record: PropRecord,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedCamera {
    pub name: String,
    pub record: PropRecord,
}

impl FigureRecord {
    #[must_use]
    pub fn model_file(&self) -> ModelFile {
        ModelFile::from_parts(&self.model, self.member.as_deref())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ReferenceVideo {
    pub path: PathBuf,
    pub start: f64,
    pub opacity: f32,
}

impl ReferenceVideo {
    pub const OPACITY: f32 = 0.5;

    #[must_use]
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            start: 0.0,
            opacity: Self::OPACITY,
        }
    }

    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.start.is_finite() && (0.0..=1.0).contains(&self.opacity)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SceneSettings {
    pub output: OutputSize,
    pub physics: bool,
    pub liquid: FluidSettings,
    pub editing: Mode,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scene {
    pub figures: Vec<FigureRecord>,
    pub camera: Option<CameraMotion>,
    pub look: Look,
    pub emitters: Vec<Emitter>,
    pub wind: WindMotion,
    pub stage: Option<PlacedProp>,
    pub accessories: Vec<PlacedProp>,
    pub cameras: Vec<PlacedCamera>,
    pub sound: Arrangement,
    pub reference: Option<ReferenceVideo>,
    pub settings: SceneSettings,
}

impl Scene {
    pub const EXTENSION: &'static str = "ranimate";
    pub const MIME: &'static str = "model/x.rikka-animate";

    #[must_use]
    pub fn new(settings: SceneSettings) -> Self {
        Self {
            figures: Vec::new(),
            camera: None,
            look: Look::default(),
            emitters: Vec::new(),
            wind: WindMotion::default(),
            stage: None,
            accessories: Vec::new(),
            cameras: Vec::new(),
            sound: Arrangement::default(),
            reference: None,
            settings,
        }
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        Ok(FORMAT.save_document(path, &self.body(path)?, reopens)?)
    }

    fn encode(&self, path: &Path) -> Result<String> {
        Ok(FORMAT.encode_document(&self.body(path)?, reopens)?)
    }

    fn body(&self, path: &Path) -> Result<SceneBody> {
        let folder = folder_of(path).map_err(Error::Folder)?;
        let mut files: Vec<FileEntry> = self
            .references()?
            .into_iter()
            .map(|reference| FileEntry {
                relative: relative_path(&reference.path, &folder),
                path: reference.path,
            })
            .collect();
        files.dedup_by(|one, other| one.path == other.path);
        Ok(SceneBody::from_scene(self, files))
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let folder = folder_of(path).map_err(Error::Folder)?;
        let body: SceneBody = FORMAT.load(path)?;
        let resolved: BTreeMap<PathBuf, PathBuf> = body
            .files
            .iter()
            .map(|entry| {
                let found = locate(&entry.path, entry.relative.as_deref(), &folder);
                (entry.path.clone(), found)
            })
            .collect();
        let mut scene = body.scene()?;
        scene.map_files(&mut |_, file| match resolved.get(file) {
            Some(found) => found.clone(),
            None => folder.join(file),
        })?;
        Ok(scene)
    }
}

fn reopens(body: SceneBody) -> Result<()> {
    body.scene().map(drop)
}
