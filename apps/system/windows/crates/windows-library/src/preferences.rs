use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rikka_file_format::JsonFormat;
use serde::{Deserialize, Serialize};
use windows_files::Lock;
use windows_prefix::PrefixId;
use windows_settings::LaunchSettings;

use crate::app::{App, Target};
use crate::error::Result;

const FORMAT: JsonFormat = JsonFormat::new("rikka-windows-preferences");

const FILE: &str = "preferences.json";

const LOCK_KEY: &str = "preferences";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "policy", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PrefixPolicy {
    #[default]
    Own,
    Shared {
        prefix: PrefixId,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    pub launch: LaunchSettings,
    pub prefix: PrefixPolicy,
    pub desktop_entries: bool,
}

impl Default for Preferences {
    fn default() -> Preferences {
        Preferences {
            launch: LaunchSettings::default(),
            prefix: PrefixPolicy::default(),
            desktop_entries: true,
        }
    }
}

impl Preferences {
    #[must_use]
    pub fn new_app(&self, name: impl Into<String>, prefix: PrefixId, target: Target) -> App {
        App {
            settings: self.launch.clone(),
            ..App::new(name, prefix, target)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PreferenceStore {
    root: PathBuf,
}

impl PreferenceStore {
    pub fn open() -> Result<PreferenceStore> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(PreferenceStore::new(paths.config_dir().join("windows")))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> PreferenceStore {
        PreferenceStore { root: root.into() }
    }

    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.root.join(FILE)
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn load(&self) -> Result<Preferences> {
        match FORMAT.load(self.path()) {
            Ok(preferences) => Ok(preferences),
            Err(rikka_file_format::Error::Read { source, .. })
                if source.kind() == ErrorKind::NotFound =>
            {
                Ok(Preferences::default())
            }
            Err(error) => Err(error.into()),
        }
    }

    pub fn save(&self, preferences: &Preferences) -> Result<()> {
        preferences.launch.validate()?;
        let _writing = Lock::keyed(&self.root, LOCK_KEY)?;
        Ok(FORMAT.save(self.path(), preferences)?)
    }

    pub fn update(&self, change: impl FnOnce(&mut Preferences)) -> Result<Preferences> {
        let _writing = Lock::keyed(&self.root, LOCK_KEY)?;
        let mut preferences = self.load()?;
        change(&mut preferences);
        preferences.launch.validate()?;
        FORMAT.save(self.path(), &preferences)?;
        Ok(preferences)
    }
}
