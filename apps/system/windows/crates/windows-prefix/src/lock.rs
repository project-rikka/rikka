use std::os::fd::{AsFd, BorrowedFd};

use windows_files::Lock;
use windows_registry::{Imported, KeyPath, RegFile, Registry, Value};

use crate::error::{Error, Result};
use crate::isolation;
use crate::metadata::{Grant, WindowsSettings};
use crate::prefix::Prefix;
use crate::settings;

#[must_use]
#[derive(Debug)]
pub struct SharedLock {
    prefix: Prefix,
    lock: Lock,
}

impl SharedLock {
    pub(crate) fn new(prefix: Prefix, lock: Lock) -> SharedLock {
        SharedLock { prefix, lock }
    }

    #[must_use]
    pub fn prefix(&self) -> &Prefix {
        &self.prefix
    }
}

impl AsFd for SharedLock {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.lock.as_fd()
    }
}

#[must_use]
#[derive(Debug)]
pub struct ExclusiveLock {
    prefix: Prefix,
    lock: Lock,
}

impl ExclusiveLock {
    pub(crate) fn new(prefix: Prefix, lock: Lock) -> ExclusiveLock {
        ExclusiveLock { prefix, lock }
    }

    #[must_use]
    pub fn prefix(&self) -> &Prefix {
        &self.prefix
    }

    pub fn registry(&self) -> Result<Registry> {
        self.require_initialized()?;
        Ok(Registry::load(self.prefix.wine_prefix())?)
    }

    pub fn edit_registry<T>(
        &self,
        edit: impl FnOnce(&mut Registry) -> windows_registry::Result<T>,
    ) -> Result<T> {
        let mut registry = self.registry()?;
        let result = edit(&mut registry)?;
        registry.save()?;
        Ok(result)
    }

    pub fn set_value(&self, key: &KeyPath, name: &str, value: impl Into<Value>) -> Result<()> {
        let value = value.into();
        self.edit_registry(|registry| registry.set_value(key, name, value))
    }

    pub fn import(&self, file: &RegFile) -> Result<Imported> {
        self.edit_registry(|registry| Ok(registry.import(file)))
    }

    pub fn apply_settings(&self, wanted: &WindowsSettings) -> Result<()> {
        settings::validate(wanted)?;
        let applied = self.prefix.metadata()?.settings;
        self.edit_registry(|registry| settings::apply(registry, wanted, &applied))?;
        self.prefix.update_metadata(|metadata| {
            metadata.settings = wanted.clone();
            Ok(())
        })
    }

    pub fn set_grants(&self, grants: Vec<Grant>) -> Result<()> {
        isolation::validate(&grants)?;
        if self.prefix.is_initialized() {
            isolation::isolate(&self.prefix, &grants)?;
        }
        self.prefix.update_metadata(|metadata| {
            metadata.grants = grants;
            Ok(())
        })
    }

    pub fn isolate(&self) -> Result<()> {
        self.require_initialized()?;
        isolation::isolate(&self.prefix, &self.prefix.metadata()?.grants)
    }

    fn require_initialized(&self) -> Result<()> {
        if self.prefix.is_initialized() {
            Ok(())
        } else {
            Err(Error::NotInitialized(self.prefix.id().clone()))
        }
    }
}

impl AsFd for ExclusiveLock {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.lock.as_fd()
    }
}
