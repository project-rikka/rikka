use std::path::{Path, PathBuf};

use windows_files::{Lock, LockMode};

use crate::error::{Error, Result};
use crate::id::PrefixId;
use crate::lock::{ExclusiveLock, SharedLock};
use crate::metadata::{FORMAT, Metadata, UserFolder};

pub const WINDOWS_USER: &str = "steamuser";

const WINE_PREFIX: &str = "pfx";

const HOME: &str = "home";

const METADATA: &str = "prefix.json";

const LOCK: &str = ".lock";

const METADATA_LOCK: &str = ".metadata.lock";

const HIVES: [&str; 3] = ["system.reg", "user.reg", "userdef.reg"];

const START_MENU_PROGRAMS: &str = "Microsoft/Windows/Start Menu/Programs";

const ROAMING: &str = "AppData/Roaming";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefix {
    id: PrefixId,
    root: PathBuf,
}

impl Prefix {
    pub(crate) fn new(id: PrefixId, root: PathBuf) -> Prefix {
        Prefix { id, root }
    }

    #[must_use]
    pub fn id(&self) -> &PrefixId {
        &self.id
    }

    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    #[must_use]
    pub fn wine_prefix(&self) -> PathBuf {
        self.root.join(WINE_PREFIX)
    }

    #[must_use]
    pub fn home(&self) -> PathBuf {
        self.root.join(HOME)
    }

    #[must_use]
    pub fn metadata_path(&self) -> PathBuf {
        self.root.join(METADATA)
    }

    #[must_use]
    pub fn dosdevices(&self) -> PathBuf {
        self.wine_prefix().join("dosdevices")
    }

    #[must_use]
    pub fn drive_c(&self) -> PathBuf {
        self.wine_prefix().join("drive_c")
    }

    #[must_use]
    pub fn system32(&self) -> PathBuf {
        self.drive_c().join("windows/system32")
    }

    #[must_use]
    pub fn syswow64(&self) -> PathBuf {
        self.drive_c().join("windows/syswow64")
    }

    #[must_use]
    pub fn user_dir(&self) -> PathBuf {
        self.drive_c().join("users").join(WINDOWS_USER)
    }

    #[must_use]
    pub fn user_folder(&self, folder: UserFolder) -> PathBuf {
        self.user_dir().join(folder.relative_path())
    }

    #[must_use]
    pub fn common_start_menu(&self) -> PathBuf {
        self.drive_c().join("ProgramData").join(START_MENU_PROGRAMS)
    }

    #[must_use]
    pub fn user_start_menu(&self) -> PathBuf {
        self.user_dir().join(ROAMING).join(START_MENU_PROGRAMS)
    }

    #[must_use]
    pub fn is_initialized(&self) -> bool {
        let wine_prefix = self.wine_prefix();
        HIVES.iter().all(|hive| wine_prefix.join(hive).is_file()) && self.drive_c().is_dir()
    }

    pub fn metadata(&self) -> Result<Metadata> {
        Ok(FORMAT.load(self.metadata_path())?)
    }

    pub fn rename(&self, name: &str) -> Result<()> {
        let name = valid_name(name)?;
        self.update_metadata(|metadata| {
            metadata.name = name;
            Ok(())
        })
    }

    pub fn set_runner(&self, runner: &str) -> Result<()> {
        self.update_metadata(|metadata| {
            metadata.runner = Some(runner.to_owned());
            Ok(())
        })
    }

    pub fn lock_shared(&self) -> Result<SharedLock> {
        let lock = self.lock_file(LOCK, LockMode::Shared)?;
        Ok(SharedLock::new(self.clone(), lock))
    }

    pub fn try_lock_shared(&self) -> Result<Option<SharedLock>> {
        let lock = self.try_lock_file(LOCK, LockMode::Shared)?;
        Ok(lock.map(|lock| SharedLock::new(self.clone(), lock)))
    }

    pub fn lock_exclusive(&self) -> Result<ExclusiveLock> {
        let lock = self.lock_file(LOCK, LockMode::Exclusive)?;
        Ok(ExclusiveLock::new(self.clone(), lock))
    }

    pub fn try_lock_exclusive(&self) -> Result<Option<ExclusiveLock>> {
        let lock = self.try_lock_file(LOCK, LockMode::Exclusive)?;
        Ok(lock.map(|lock| ExclusiveLock::new(self.clone(), lock)))
    }

    pub(crate) fn save_metadata(&self, metadata: &Metadata) -> Result<()> {
        Ok(FORMAT.save(self.metadata_path(), metadata)?)
    }

    pub(crate) fn update_metadata(
        &self,
        update: impl FnOnce(&mut Metadata) -> Result<()>,
    ) -> Result<()> {
        let _guard = self.lock_file(METADATA_LOCK, LockMode::Exclusive)?;
        let mut metadata = self.metadata()?;
        update(&mut metadata)?;
        self.save_metadata(&metadata)
    }

    fn lock_file(&self, name: &str, mode: LockMode) -> Result<Lock> {
        Ok(Lock::acquire(self.lock_path(name)?, mode)?)
    }

    fn try_lock_file(&self, name: &str, mode: LockMode) -> Result<Option<Lock>> {
        Ok(Lock::try_acquire(self.lock_path(name)?, mode)?)
    }

    fn lock_path(&self, name: &str) -> Result<PathBuf> {
        if !self.root.is_dir() {
            return Err(Error::NotFound(self.id.clone()));
        }
        Ok(self.root.join(name))
    }
}

pub(crate) fn valid_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::EmptyName);
    }
    Ok(name.to_owned())
}
