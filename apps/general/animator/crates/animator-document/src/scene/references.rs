use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use animator_look::shared_library;
use animator_prop::PropSource;
use rikka_model_core::ModelFile;

use super::Scene;
use crate::error::Result;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileKind {
    Model,
    Prop,
    Sound,
    LookAsset,
    Video,
}

impl FileKind {
    pub(super) fn folder(self) -> &'static str {
        match self {
            Self::Model => "models",
            Self::Prop => "props",
            Self::Sound => "sounds",
            Self::LookAsset => "look",
            Self::Video => "videos",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Reference {
    pub path: PathBuf,
    pub kind: FileKind,
}

impl Scene {
    pub fn references(&self) -> Result<Vec<Reference>> {
        let mut found: BTreeMap<PathBuf, FileKind> = BTreeMap::new();
        let mut note = |kind: FileKind, path: &Path| {
            found
                .entry(path.to_path_buf())
                .and_modify(|held| *held = (*held).min(kind))
                .or_insert(kind);
        };
        for figure in &self.figures {
            note(FileKind::Model, &figure.model);
        }
        for file in self
            .stage
            .iter()
            .chain(&self.accessories)
            .filter_map(|prop| prop.source.file())
        {
            note(FileKind::Prop, file.path());
        }
        for media in self.sound.media() {
            note(FileKind::Sound, media);
        }
        if let Some(reference) = &self.reference {
            note(FileKind::Video, &reference.path);
        }
        let mut look = self.look.clone();
        look.map_assets(shared_library(), |asset| {
            if !asset.is_empty() {
                note(FileKind::LookAsset, Path::new(asset));
            }
            asset.to_owned()
        })?;
        Ok(found
            .into_iter()
            .map(|(path, kind)| Reference { path, kind })
            .collect())
    }

    pub fn relink(&mut self, links: &BTreeMap<PathBuf, PathBuf>) -> Result<()> {
        self.map_files(&mut |_, file| {
            links
                .get(file)
                .cloned()
                .unwrap_or_else(|| file.to_path_buf())
        })
    }

    pub(super) fn map_files(
        &mut self,
        map: &mut dyn FnMut(FileKind, &Path) -> PathBuf,
    ) -> Result<()> {
        for figure in &mut self.figures {
            figure.model = map(FileKind::Model, &figure.model);
        }
        for prop in self.stage.iter_mut().chain(&mut self.accessories) {
            match &mut prop.source {
                PropSource::File(file) => *file = mapped(map, file),
                PropSource::Garment(garment) => garment.model = mapped(map, &garment.model),
                PropSource::Builtin(_) => {}
            }
        }
        self.sound.map_media(|media| map(FileKind::Sound, media));
        if let Some(reference) = &mut self.reference {
            reference.path = map(FileKind::Video, &reference.path);
        }
        self.look
            .map_assets(shared_library(), |asset| match asset.is_empty() {
                true => String::new(),
                false => map(FileKind::LookAsset, Path::new(asset))
                    .to_string_lossy()
                    .into_owned(),
            })?;
        Ok(())
    }
}

fn mapped(map: &mut dyn FnMut(FileKind, &Path) -> PathBuf, file: &ModelFile) -> ModelFile {
    ModelFile::from_parts(map(FileKind::Prop, file.path()), file.member())
}
