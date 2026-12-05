use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::error::{Error, Result};
use crate::hive::{Hive, NamedValue};
use crate::import::{Imported, RegFile};
use crate::key::{CURRENT_USER_SID, KeyPath};
use crate::route::{self, Follow, Located, Mounts};
use crate::value::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HiveFile {
    System,
    User,
    UserDefault,
}

impl HiveFile {
    pub const ALL: [HiveFile; 3] = [HiveFile::System, HiveFile::User, HiveFile::UserDefault];

    #[must_use]
    pub fn file_name(self) -> &'static str {
        match self {
            HiveFile::System => "system.reg",
            HiveFile::User => "user.reg",
            HiveFile::UserDefault => "userdef.reg",
        }
    }

    fn base(self) -> Vec<String> {
        let base: &[&str] = match self {
            HiveFile::System => &["Machine"],
            HiveFile::User => &["User", CURRENT_USER_SID],
            HiveFile::UserDefault => &["User", ".Default"],
        };
        base.iter().map(|&component| component.to_owned()).collect()
    }
}

#[derive(Clone, Debug)]
pub struct Registry {
    folder: PathBuf,
    hives: Vec<Mounted>,
}

#[derive(Clone, Debug)]
struct Mounted {
    file: HiveFile,
    base: Vec<String>,
    hive: Hive,
}

impl Registry {
    pub fn load(prefix: impl AsRef<Path>) -> Result<Registry> {
        let folder = prefix.as_ref().to_path_buf();
        let hives = HiveFile::ALL
            .into_iter()
            .map(|file| {
                Ok(Mounted {
                    file,
                    base: file.base(),
                    hive: Hive::load(folder.join(file.file_name()))?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Registry { folder, hives })
    }

    pub fn save(&mut self) -> Result<()> {
        for mounted in &mut self.hives {
            if mounted.hive.is_modified() {
                mounted
                    .hive
                    .save(self.folder.join(mounted.file.file_name()))?;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    #[must_use]
    pub fn hive(&self, file: HiveFile) -> &Hive {
        &self.hives[file as usize].hive
    }

    #[must_use]
    pub fn is_modified(&self) -> bool {
        self.hives.iter().any(|mounted| mounted.hive.is_modified())
    }

    pub fn set_edit_time(&mut self, time: Timestamp) {
        for mounted in &mut self.hives {
            mounted.hive.set_edit_time(time);
        }
    }

    #[must_use]
    pub fn contains_key(&self, key: &KeyPath) -> bool {
        self.locate(key, Follow::Whole).is_some_and(|located| {
            self.hives[located.index]
                .hive
                .contains_key_at(&located.path)
        })
    }

    #[must_use]
    pub fn subkeys(&self, key: &KeyPath) -> Vec<String> {
        self.locate(key, Follow::Whole)
            .map(|located| self.hives[located.index].hive.subkeys_at(&located.path))
            .unwrap_or_default()
    }

    #[must_use]
    pub fn values(&self, key: &KeyPath) -> Vec<NamedValue> {
        self.locate(key, Follow::Whole)
            .map(|located| self.hives[located.index].hive.values_at(&located.path))
            .unwrap_or_default()
    }

    #[must_use]
    pub fn value(&self, key: &KeyPath, name: &str) -> Option<Value> {
        let located = self.locate(key, Follow::Whole)?;
        self.hives[located.index].hive.value_at(&located.path, name)
    }

    pub fn set_value(&mut self, key: &KeyPath, name: &str, value: impl Into<Value>) -> Result<()> {
        let located = self.require(key, Follow::Whole)?;
        self.hives[located.index]
            .hive
            .set_value_at(located.path, name, &value.into());
        Ok(())
    }

    pub fn delete_value(&mut self, key: &KeyPath, name: &str) -> Result<bool> {
        let located = self.require(key, Follow::Whole)?;
        Ok(self.hives[located.index]
            .hive
            .delete_value_at(&located.path, name))
    }

    pub fn create_key(&mut self, key: &KeyPath) -> Result<bool> {
        let located = self.require(key, Follow::Whole)?;
        Ok(self.hives[located.index].hive.create_key_at(located.path))
    }

    pub fn delete_key(&mut self, key: &KeyPath) -> Result<bool> {
        let located = self.require(key, Follow::Parents)?;
        if located.path.is_empty() {
            return Err(Error::RootDeletion(key.to_string()));
        }
        Ok(self.hives[located.index].hive.delete_key_at(&located.path))
    }

    pub fn import(&mut self, file: &RegFile) -> Imported {
        route::import(self, file)
    }

    fn locate(&self, key: &KeyPath, follow: Follow) -> Option<Located> {
        route::locate(self, key, follow)
    }

    fn require(&self, key: &KeyPath, follow: Follow) -> Result<Located> {
        self.locate(key, follow)
            .ok_or_else(|| Error::OutsideHives(key.to_string()))
    }
}

impl Mounts for Registry {
    fn count(&self) -> usize {
        self.hives.len()
    }

    fn base(&self, index: usize) -> &[String] {
        &self.hives[index].base
    }

    fn hive(&self, index: usize) -> &Hive {
        &self.hives[index].hive
    }

    fn hive_mut(&mut self, index: usize) -> &mut Hive {
        &mut self.hives[index].hive
    }
}
