use std::fs::{self, File};
use std::os::fd::{AsFd, BorrowedFd};
use std::path::{Path, PathBuf};

use rustix::fs::FlockOperation;
use rustix::io::Errno;

use crate::error::{Error, Result};

const LOCKS: &str = ".locks";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockMode {
    Shared,
    Exclusive,
}

impl LockMode {
    fn blocking(self) -> FlockOperation {
        match self {
            LockMode::Shared => FlockOperation::LockShared,
            LockMode::Exclusive => FlockOperation::LockExclusive,
        }
    }

    fn immediate(self) -> FlockOperation {
        match self {
            LockMode::Shared => FlockOperation::NonBlockingLockShared,
            LockMode::Exclusive => FlockOperation::NonBlockingLockExclusive,
        }
    }
}

#[must_use]
#[derive(Debug)]
pub struct Lock {
    file: File,
    path: PathBuf,
    mode: LockMode,
}

impl Lock {
    pub fn keyed(root: &Path, key: &str) -> Result<Lock> {
        let folder = root.join(LOCKS);
        fs::create_dir_all(&folder).map_err(Error::at(&folder))?;
        Lock::acquire(folder.join(format!("{key}.lock")), LockMode::Exclusive)
    }

    pub fn acquire(path: impl Into<PathBuf>, mode: LockMode) -> Result<Lock> {
        let path = path.into();
        let file = open(&path)?;
        flock(&file, mode.blocking()).map_err(Error::at(&path))?;
        Ok(Lock { file, path, mode })
    }

    pub fn try_acquire(path: impl Into<PathBuf>, mode: LockMode) -> Result<Option<Lock>> {
        let path = path.into();
        let file = open(&path)?;
        Ok(flock(&file, mode.immediate())
            .map_err(Error::at(&path))?
            .then_some(Lock { file, path, mode }))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn mode(&self) -> LockMode {
        self.mode
    }
}

impl AsFd for Lock {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

fn flock(file: &File, operation: FlockOperation) -> std::io::Result<bool> {
    loop {
        match rustix::fs::flock(file, operation) {
            Ok(()) => return Ok(true),
            Err(Errno::WOULDBLOCK) => return Ok(false),
            Err(Errno::INTR) => {}
            Err(errno) => return Err(errno.into()),
        }
    }
}

fn open(path: &Path) -> Result<File> {
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(Error::at(path))
}
