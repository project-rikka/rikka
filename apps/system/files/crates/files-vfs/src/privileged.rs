use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use files_core::{Entry, Location};
use rikka_file_admin::Admin;
use rikka_file_operations::{Attributes, Landed, Sink, Store};
use rikka_sync::Mutex;

use crate::admin::AdminBackend;
use crate::backend::Backend as _;
use crate::error::{Error, Result};
use crate::operation::ReadSink;
use crate::vfs::Vfs;

#[derive(Debug)]
pub struct Privileged {
    vfs: Arc<Vfs>,
    elevated: Mutex<Option<Arc<Admin>>>,
}

impl Privileged {
    #[must_use]
    pub fn new(vfs: Arc<Vfs>, elevated: Option<Arc<Admin>>) -> Self {
        Self {
            vfs,
            elevated: Mutex::new(elevated),
        }
    }

    #[must_use]
    pub fn session(&self) -> Option<Arc<Admin>> {
        self.elevated.lock().clone()
    }

    pub fn create(&self, at: &Location, folder: bool) -> Result<()> {
        match folder {
            true => self.create_directory(at),
            false => self.retry(at, self.vfs.create_file(at), |admin, at| {
                admin.create_file(at)
            }),
        }
    }

    pub fn rename(&self, at: &Location, name: &str) -> Result<Location> {
        self.retry(at, self.vfs.rename(at, name), |admin, at| {
            admin.rename(at, name).map(|renamed| renamed.unprivileged())
        })
    }

    fn is_elevated(&self) -> bool {
        self.elevated.lock().is_some()
    }

    fn retry<T>(
        &self,
        at: &Location,
        attempt: Result<T>,
        again: impl FnOnce(&AdminBackend, &Location) -> Result<T>,
    ) -> Result<T> {
        if !matches!(attempt, Err(Error::Denied { .. })) || !at.is_local() || !self.is_elevated() {
            return attempt;
        }
        let Some(privileged) = at.privileged() else {
            return attempt;
        };
        again(self.vfs.admin(), &privileged).map_err(|error| error.map(|at| at.unprivileged()))
    }
}

fn unprivileged(mut entry: Entry) -> Entry {
    entry.location = entry.location.unprivileged();
    entry
}

impl Store for Privileged {
    type Location = Location;
    type Item = Entry;

    fn stat(&self, at: &Location) -> Result<Entry> {
        self.retry(at, self.vfs.stat(at), |admin, at| {
            admin.stat(at).map(unprivileged)
        })
    }

    fn walk(&self, at: &Location) -> Result<Vec<Entry>> {
        self.retry(at, self.vfs.walk(at), |admin, at| {
            admin
                .walk(at)
                .map(|entries| entries.into_iter().map(unprivileged).collect())
        })
    }

    fn create_directory(&self, at: &Location) -> Result<()> {
        self.retry(at, self.vfs.create_directory(at), |admin, at| {
            admin.create_directory(at)
        })
    }

    fn delete(&self, at: &Location) -> Result<()> {
        self.retry(at, self.vfs.delete(at), |admin, at| admin.delete(at))
    }

    fn trash(&self, at: &Location) -> Result<Location> {
        self.vfs.trash(at)
    }

    fn restore(&self, at: &Location) -> Result<Location> {
        self.vfs.restore(at)
    }

    fn read(&self, at: &Location) -> Result<Box<dyn Read + Send>> {
        self.retry(at, self.vfs.read(at), |admin, at| admin.read(at))
    }

    fn read_each(&self, at: &[Location], take: &mut ReadSink<'_>) -> Result<()> {
        if !self.is_elevated() {
            return self.vfs.read_each(at, take);
        }
        for (position, location) in at.iter().enumerate() {
            match self.read(location) {
                Ok(mut source) => take(position, Ok(&mut source))?,
                Err(error) => take(position, Err(error))?,
            }
        }
        Ok(())
    }

    fn write(&self, at: &Location) -> Result<Box<dyn Sink>> {
        self.retry(at, self.vfs.write(at), |admin, at| admin.write(at))
    }

    fn copy_contents(
        &self,
        from: &Location,
        to: &Location,
        landed: &mut Landed<'_>,
    ) -> Option<Result<Box<dyn Sink>>> {
        match self.vfs.copy_contents(from, to, landed) {
            Some(Err(Error::Denied { .. })) if self.is_elevated() => None,
            copied => copied,
        }
    }

    fn link(&self, target: &Path, at: &Location) -> Result<()> {
        self.retry(at, self.vfs.link(target, at), |admin, at| {
            admin.link(target, at)
        })
    }

    fn set_attributes(&self, at: &Location, attributes: Attributes) -> Result<()> {
        self.retry(at, self.vfs.set_attributes(at, attributes), |admin, at| {
            admin.set_attributes(at, attributes)
        })
    }

    fn can_rename_across(&self, from: &Location, to: &Location) -> bool {
        self.vfs.can_rename_across(from, to)
    }

    fn rename_across(&self, from: &Location, to: &Location) -> Result<()> {
        let Some(target) = to.privileged().filter(|_| to.is_local()) else {
            return self.vfs.rename_across(from, to);
        };
        self.retry(from, self.vfs.rename_across(from, to), |admin, from| {
            admin.rename_across(from, &target)
        })
    }

    fn can_elevate(&self) -> bool {
        Admin::is_available() && !self.is_elevated()
    }

    fn elevate(&self, at: &Location) -> Result<()> {
        match self.vfs.grant_admin() {
            Ok(admin) => {
                *self.elevated.lock() = Some(admin);
                Ok(())
            }
            Err(rikka_file_admin::Error::Dismissed) => Err(Error::Denied { at: at.clone() }),
            Err(error) => Err(Error::Other {
                at: at.clone(),
                message: error.to_string(),
            }),
        }
    }
}
