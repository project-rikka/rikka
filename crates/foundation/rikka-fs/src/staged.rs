use std::ffi::{OsStr, OsString};
use std::fs::{self, File, OpenOptions};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
#[cfg(unix)]
use std::os::fd::{AsFd, BorrowedFd};
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt as _;
#[cfg(windows)]
use std::os::windows::fs::OpenOptionsExt as _;
#[cfg(windows)]
use std::os::windows::io::{AsHandle, BorrowedHandle};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::permissions;
use crate::rename::{rename_new, rename_over};
use crate::replace::{Durability, Mode};
use crate::symlinks::resolve_symlinks;

#[cfg(unix)]
const STAGING_MODE: u32 = 0o600;
#[cfg(windows)]
const STAGING_ACCESS: u32 =
    windows::Win32::Foundation::GENERIC_WRITE.0 | windows::Win32::Storage::FileSystem::WRITE_DAC.0;
const STAGING_SUFFIX: &str = ".new";
const LONGEST_NAME: usize = 255;
const MAX_NAME_ATTEMPTS: usize = 64;

#[derive(Debug)]
pub struct Staged {
    file: File,
    staging: PathBuf,
    target: PathBuf,
    mode: Mode,
    durability: Durability,
    committed: bool,
}

impl Staged {
    pub(crate) fn create(
        path: &Path,
        mode: Mode,
        durability: Durability,
        keep_extension: bool,
    ) -> io::Result<Staged> {
        let target = resolve_symlinks(path)?;
        let folder = folder_of(&target);
        let mut made_folder = false;
        let name = target
            .file_name()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
        let extension = target.extension().filter(|_| keep_extension);

        let names = RandomState::new();
        for attempt in 0..MAX_NAME_ATTEMPTS {
            let staging = folder.join(staging_name(name, names.hash_one(attempt), extension));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            options.mode(STAGING_MODE);
            #[cfg(windows)]
            options.access_mode(STAGING_ACCESS);
            match options.open(&staging) {
                Ok(file) => {
                    return Ok(Staged {
                        file,
                        staging,
                        target,
                        mode,
                        durability,
                        committed: false,
                    });
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound && !made_folder => {
                    fs::create_dir_all(&folder)?;
                    made_folder = true;
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("no free staging name beside {}", target.display()),
        ))
    }

    pub fn target(&self) -> &Path {
        &self.target
    }

    pub fn path(&self) -> &Path {
        &self.staging
    }

    /// Commits a copy of another file: under the permission bits `mode` and the modification time
    /// `modified` of the original, where the file system can keep them.
    ///
    /// A file already at the target still passes on its owner and access list.
    pub fn commit_copy(mut self, mode: u32, modified: Option<SystemTime>) -> io::Result<()> {
        self.mode = Mode::Copied(mode);
        (&self.file).flush()?;
        if let Some(modified) = modified {
            unless_refused(self.file.set_modified(modified))?;
        }
        self.commit()
    }

    pub fn commit(mut self) -> io::Result<()> {
        self.settle(Some(&self.target))?;
        rename_over(&self.staging, &self.target)?;
        self.committed = true;
        #[cfg(unix)]
        self.durability.sync_folder(&folder_of(&self.target))?;
        Ok(())
    }

    pub fn commit_unused(
        mut self,
        candidates: impl IntoIterator<Item = PathBuf>,
    ) -> io::Result<PathBuf> {
        self.settle(None)?;
        for candidate in candidates {
            match rename_new(&self.staging, &candidate) {
                Ok(()) => {
                    self.committed = true;
                    #[cfg(unix)]
                    self.durability.sync_folder(&folder_of(&candidate))?;
                    return Ok(candidate);
                }
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("every name for {} is taken", self.target.display()),
        ))
    }

    fn settle(&self, replaced: Option<&Path>) -> io::Result<()> {
        (&self.file).flush()?;
        permissions::apply(&self.file, self.mode, replaced)?;
        match self.durability {
            Durability::Synced => self.file.sync_all(),
            Durability::Unsynced => Ok(()),
        }
    }
}

impl Write for Staged {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(unix)]
impl AsFd for Staged {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.file.as_fd()
    }
}

#[cfg(windows)]
impl AsHandle for Staged {
    fn as_handle(&self) -> BorrowedHandle<'_> {
        self.file.as_handle()
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.committed {
            let _ = fs::remove_file(&self.staging);
        }
    }
}

fn staging_name(name: &OsStr, nonce: u64, extension: Option<&OsStr>) -> OsString {
    let mut suffix = OsString::from(format!(".{nonce:016x}{STAGING_SUFFIX}"));
    if let Some(extension) = extension {
        suffix.push(".");
        suffix.push(extension);
    }
    let room = LONGEST_NAME.saturating_sub(1 + suffix.len());
    let name = name.to_string_lossy();
    let mut staging = OsString::from(format!(".{}", &name[..name.floor_char_boundary(room)]));
    staging.push(suffix);
    staging
}

pub(crate) fn unless_refused(changed: io::Result<()>) -> io::Result<()> {
    match changed {
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::PermissionDenied | io::ErrorKind::Unsupported
            ) =>
        {
            Ok(())
        }
        changed => changed,
    }
}

fn folder_of(target: &Path) -> PathBuf {
    match target.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

#[cfg(unix)]
impl Durability {
    fn sync_folder(self, folder: &Path) -> io::Result<()> {
        if self == Durability::Unsynced {
            return Ok(());
        }
        match File::open(folder)?.sync_all() {
            Err(error) if error.kind() == io::ErrorKind::InvalidInput => Ok(()),
            synced => synced,
        }
    }
}
