use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::error::{Error, Result, io};
use crate::id::PrefixId;
use crate::metadata::Metadata;
use crate::prefix::{Prefix, valid_name};

const WINDOWS: &str = "windows";

const PREFIXES: &str = "prefixes";

const CREATE_ATTEMPTS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefixes {
    root: PathBuf,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub prefixes: Vec<Entry>,
    pub unreadable: Vec<Unreadable>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub prefix: Prefix,
    pub metadata: Metadata,
}

#[derive(Debug)]
pub struct Unreadable {
    pub prefix: Prefix,
    pub error: Error,
}

impl Prefixes {
    pub fn open() -> Result<Prefixes> {
        let paths = rikka_dirs::Paths::resolve()?;
        Ok(Prefixes::new(paths.data_dir().join(WINDOWS).join(PREFIXES)))
    }

    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Prefixes {
        Prefixes { root: root.into() }
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn create(&self, name: &str) -> Result<Entry> {
        let name = valid_name(name)?;
        fs::create_dir_all(&self.root).map_err(io("create", &self.root))?;
        let mut attempts = 0;
        let prefix = loop {
            let id = PrefixId::generate();
            let folder = self.root.join(id.as_str());
            match fs::create_dir(&folder) {
                Ok(()) => break Prefix::new(id, folder),
                Err(error)
                    if error.kind() == ErrorKind::AlreadyExists && attempts < CREATE_ATTEMPTS =>
                {
                    attempts += 1;
                }
                Err(error) => return Err(io("create", folder)(error)),
            }
        };
        let metadata = Metadata::new(name, Timestamp::now());
        let created = fs::create_dir(prefix.home())
            .map_err(io("create", prefix.home()))
            .and_then(|()| prefix.save_metadata(&metadata));
        if let Err(error) = created {
            if let Err(cleanup) = fs::remove_dir_all(prefix.root()) {
                tracing::warn!(%cleanup, path = %prefix.root().display(), "failed to remove half-created prefix");
            }
            return Err(error);
        }
        Ok(Entry { prefix, metadata })
    }

    pub fn get(&self, id: &PrefixId) -> Result<Prefix> {
        let folder = self.root.join(id.as_str());
        match fs::symlink_metadata(&folder) {
            Ok(found) if found.file_type().is_symlink() => {
                Err(Error::SymlinkedPrefix { path: folder })
            }
            Ok(found) if found.is_dir() => Ok(Prefix::new(id.clone(), folder)),
            Ok(_) => Err(Error::NotFound(id.clone())),
            Err(error) if error.kind() == ErrorKind::NotFound => Err(Error::NotFound(id.clone())),
            Err(error) => Err(io("inspect", folder)(error)),
        }
    }

    #[must_use]
    pub fn containing(&self, path: &Path) -> Option<Prefix> {
        let relative = path.strip_prefix(&self.root).ok()?;
        let id = relative
            .components()
            .next()?
            .as_os_str()
            .to_str()
            .and_then(|name| PrefixId::new(name).ok())?;
        self.get(&id).ok()
    }

    pub fn list(&self) -> Result<Listing> {
        let entries = match fs::read_dir(&self.root) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Listing::default()),
            Err(error) => return Err(io("read", &self.root)(error)),
        };
        let mut listing = Listing::default();
        for entry in entries {
            let entry = entry.map_err(io("read", &self.root))?;
            let is_folder = entry
                .file_type()
                .map_err(io("inspect", entry.path()))?
                .is_dir();
            let Some(id) = entry
                .file_name()
                .to_str()
                .and_then(|name| PrefixId::new(name).ok())
            else {
                continue;
            };
            if !is_folder {
                continue;
            }
            let prefix = Prefix::new(id, entry.path());
            match prefix.metadata() {
                Ok(metadata) => listing.prefixes.push(Entry { prefix, metadata }),
                Err(error) => listing.unreadable.push(Unreadable { prefix, error }),
            }
        }
        listing.prefixes.sort_by(|left, right| {
            (left.metadata.created, left.prefix.id())
                .cmp(&(right.metadata.created, right.prefix.id()))
        });
        listing
            .unreadable
            .sort_by(|left, right| left.prefix.id().cmp(right.prefix.id()));
        Ok(listing)
    }

    pub fn delete(&self, id: &PrefixId) -> Result<()> {
        if fs::symlink_metadata(&self.root).is_ok_and(|found| found.file_type().is_symlink()) {
            return Err(Error::SymlinkedPrefix {
                path: self.root.clone(),
            });
        }
        let prefix = self.get(id)?;
        let _lock = prefix
            .try_lock_exclusive()?
            .ok_or_else(|| Error::Busy(id.clone()))?;
        fs::remove_dir_all(prefix.root()).map_err(io("remove", prefix.root()))
    }
}
