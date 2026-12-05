use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use windows_files::Lock;
use windows_prefix::PrefixId;

use crate::app::{App, Target};
use crate::error::{Error, Result};
use crate::id::AppId;

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-library");

const FILE: &str = "library.json";

const LOCK_KEY: &str = "library";

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    apps: Vec<App>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    root: PathBuf,
}

impl Library {
    pub fn open() -> Result<Library> {
        Ok(Library::new(windows_folder()?))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Library {
        Library { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.root.join(FILE)
    }

    pub fn list(&self) -> Result<Vec<App>> {
        let mut apps = self.load()?.apps;
        apps.sort_by(|left, right| {
            (left.name.to_lowercase(), &left.id).cmp(&(right.name.to_lowercase(), &right.id))
        });
        Ok(apps)
    }

    pub fn get(&self, id: &AppId) -> Result<App> {
        self.load()?
            .apps
            .into_iter()
            .find(|app| &app.id == id)
            .ok_or_else(|| Error::NotFound(id.clone()))
    }

    pub fn using_prefix(&self, prefix: &PrefixId) -> Result<Vec<App>> {
        Ok(self
            .list()?
            .into_iter()
            .filter(|app| &app.prefix == prefix)
            .collect())
    }

    pub fn find(&self, prefix: &PrefixId, target: &Target) -> Result<Option<App>> {
        Ok(self
            .list()?
            .into_iter()
            .find(|app| &app.prefix == prefix && &app.target == target))
    }

    pub fn add(&self, app: App) -> Result<App> {
        app.validate()?;
        let _writing = self.lock()?;
        let mut document = self.load()?;
        if document.apps.iter().any(|existing| existing.id == app.id) {
            return Err(Error::Duplicate(app.id));
        }
        document.apps.push(app.clone());
        self.save(&document)?;
        Ok(app)
    }

    pub fn update(&self, id: &AppId, change: impl FnOnce(&mut App)) -> Result<App> {
        let _writing = self.lock()?;
        let mut document = self.load()?;
        let app = document
            .apps
            .iter_mut()
            .find(|app| &app.id == id)
            .ok_or_else(|| Error::NotFound(id.clone()))?;
        let mut changed = app.clone();
        change(&mut changed);
        if &changed.id != id {
            return Err(Error::IdChanged(id.clone()));
        }
        changed.validate()?;
        *app = changed.clone();
        self.save(&document)?;
        Ok(changed)
    }

    pub fn remove(&self, id: &AppId) -> Result<App> {
        let _writing = self.lock()?;
        let mut document = self.load()?;
        let position = document
            .apps
            .iter()
            .position(|app| &app.id == id)
            .ok_or_else(|| Error::NotFound(id.clone()))?;
        let removed = document.apps.remove(position);
        self.save(&document)?;
        Ok(removed)
    }

    pub fn finish_session(&self, id: &AppId, ended: Timestamp, played: Duration) -> Result<App> {
        self.update(id, |app| {
            app.last_played = Some(ended);
            app.play_time = app.play_time.saturating_add(played);
        })
    }

    fn lock(&self) -> Result<Lock> {
        Ok(Lock::keyed(&self.root, LOCK_KEY)?)
    }

    fn load(&self) -> Result<Document> {
        match FORMAT.load(self.path()) {
            Ok(document) => Ok(document),
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == ErrorKind::NotFound =>
            {
                Ok(Document::default())
            }
            Err(error) => Err(error.into()),
        }
    }

    fn save(&self, document: &Document) -> Result<()> {
        Ok(FORMAT.save(self.path(), document)?)
    }
}

pub(crate) fn windows_folder() -> Result<PathBuf> {
    Ok(rikka_dirs::Paths::resolve()?.data_dir().join("windows"))
}
