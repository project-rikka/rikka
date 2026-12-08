use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};

use files_core::{Entry, Location, SCHEME_ADMIN};
use rikka_file_admin::Admin;
use rikka_file_operations::{Action, Sink, Store};
use rikka_mime::Database;
use rikka_sync::Mutex;

use crate::backend::{Backend, Capabilities, Detail, ListOptions};
use crate::error::{Error, Result};
use crate::stat;
use crate::watch::{Watch, WatchSink};

#[derive(Debug)]
pub struct AdminBackend {
    mime: Arc<Database>,
    session: Mutex<Weak<Admin>>,
    granting: Mutex<()>,
}

impl AdminBackend {
    #[must_use]
    pub fn new(mime: Arc<Database>) -> Self {
        Self {
            mime,
            session: Mutex::new(Weak::new()),
            granting: Mutex::new(()),
        }
    }

    pub(crate) fn grant(&self) -> std::result::Result<Arc<Admin>, rikka_file_admin::Error> {
        let _granting = self.granting.lock();
        if let Some(live) = self.session.lock().upgrade() {
            return Ok(live);
        }
        let admin = Arc::new(Admin::open()?);
        *self.session.lock() = Arc::downgrade(&admin);
        Ok(admin)
    }

    fn session(&self, at: &Location) -> Result<Arc<Admin>> {
        self.session
            .lock()
            .upgrade()
            .ok_or_else(|| Error::Denied { at: at.clone() })
    }

    fn path_of(at: &Location) -> Result<PathBuf> {
        match at.is_privileged() {
            true => Ok(at.path()),
            false => Err(Error::NoBackend { at: at.clone() }),
        }
    }

    fn entry(&self, entry: rikka_file_operations::Entry) -> Entry {
        let reading = stat::Reading {
            mime: &self.mime,
            scheme: SCHEME_ADMIN,
            detail: Detail::Typed,
        };
        let name = entry.name.clone();
        let hidden = name.starts_with('.');
        stat::adopted(&reading, entry, name, hidden)
    }

    fn with<T>(
        &self,
        at: &Location,
        work: impl FnOnce(&Admin, PathBuf) -> rikka_file_operations::Result<T, PathBuf>,
    ) -> Result<T> {
        let path = Self::path_of(at)?;
        let session = self.session(at)?;
        work(&session, path).map_err(located)
    }
}

fn located(error: rikka_file_operations::Error<PathBuf>) -> Error {
    error.map(|path| Location::from_scheme_and_path(SCHEME_ADMIN, path))
}

impl Store for AdminBackend {
    type Location = Location;
    type Item = Entry;

    fn stat(&self, at: &Location) -> Result<Entry> {
        let entry = self.with(at, |admin, path| admin.stat(&path))?;
        Ok(self.entry(entry))
    }

    fn walk(&self, at: &Location) -> Result<Vec<Entry>> {
        self.list(at, ListOptions::walk())
    }

    fn create_directory(&self, at: &Location) -> Result<()> {
        self.with(at, |admin, path| admin.create_directory(&path))
    }

    fn delete(&self, at: &Location) -> Result<()> {
        self.with(at, |admin, path| admin.delete(&path))
    }

    fn trash(&self, at: &Location) -> Result<Location> {
        Err(Error::Unsupported {
            at: at.clone(),
            action: Action::Trash,
        })
    }

    fn restore(&self, at: &Location) -> Result<Location> {
        Err(Error::Unsupported {
            at: at.clone(),
            action: Action::Restore,
        })
    }

    fn read(&self, at: &Location) -> Result<Box<dyn Read + Send>> {
        self.with(at, |admin, path| admin.read(&path))
    }

    fn write(&self, at: &Location) -> Result<Box<dyn Sink>> {
        self.with(at, |admin, path| admin.write(&path))
    }

    fn link(&self, target: &Path, at: &Location) -> Result<()> {
        self.with(at, |admin, path| admin.link(target, &path))
    }

    fn copy_metadata(&self, from: &Entry, to: &Location) -> Result<()> {
        self.with(to, |admin, path| {
            admin.set_metadata(&path, from.mode, from.modified)
        })
    }

    fn can_rename_across(&self, from: &Location, to: &Location) -> bool {
        let (Ok(source), Ok(target)) = (Self::path_of(from), Self::path_of(to)) else {
            return false;
        };
        self.session(from)
            .is_ok_and(|admin| admin.can_rename_across(&source, &target))
    }

    fn rename_across(&self, from: &Location, to: &Location) -> Result<()> {
        let target = Self::path_of(to)?;
        self.with(from, |admin, source| admin.rename_across(&source, &target))
    }
}

impl Backend for AdminBackend {
    fn scheme(&self) -> &str {
        SCHEME_ADMIN
    }

    fn list(&self, at: &Location, options: ListOptions) -> Result<Vec<Entry>> {
        let entries = self.with(at, |admin, path| admin.walk(&path))?;
        Ok(entries
            .into_iter()
            .filter(|entry| options.show_hidden || !entry.name.starts_with('.'))
            .map(|entry| self.entry(entry))
            .collect())
    }

    fn capabilities(&self, at: &Location) -> Capabilities {
        if self.session(at).is_err() {
            return Capabilities::read_only();
        }
        Capabilities {
            create: true,
            rename: true,
            delete: true,
            trash: false,
            restore: false,
            empty: false,
            watch: false,
            write: true,
            admin: true,
        }
    }

    fn create_file(&self, at: &Location) -> Result<()> {
        self.with(at, |admin, path| admin.create_file(&path))
    }

    fn rename(&self, at: &Location, name: &str) -> Result<Location> {
        let renamed = self.with(at, |admin, path| admin.rename(&path, name))?;
        Ok(Location::from_scheme_and_path(SCHEME_ADMIN, renamed))
    }

    fn watch(&self, _at: &Location, _sink: WatchSink) -> Result<Watch> {
        Ok(Watch::inert())
    }
}
