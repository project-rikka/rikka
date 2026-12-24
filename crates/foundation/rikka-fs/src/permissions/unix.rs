use std::fs::{self, File, Metadata, Permissions};
use std::io;
use std::os::fd::AsRawFd as _;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::Path;

use rustix::fs::{FileType, Gid, OFlags, Uid, XattrFlags};
use rustix::io::Errno;

use crate::replace::{Mode, PERMISSION_BITS};
use crate::staged::unless_refused;

const ACCESS_LIST: &str = "system.posix_acl_access";

const ACCESS_BITS: u32 = 0o777;

/// Sets the permission bits of the file or folder at `path`.
///
/// A symbolic link there is refused rather than followed, so nobody who may write to the folder
/// can point the change at another file.
pub fn set_mode(path: &Path, mode: u32) -> io::Result<()> {
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let entry = rustix::fs::open(path, flags, rustix::fs::Mode::empty())?;
    let kind = FileType::from_raw_mode(rustix::fs::fstat(&entry)?.st_mode);
    if kind == FileType::Symlink {
        return Err(Errno::LOOP.into());
    }
    fs::set_permissions(
        format!("/proc/self/fd/{}", entry.as_raw_fd()),
        Permissions::from_mode(mode & PERMISSION_BITS),
    )
}

pub(crate) fn apply(staged: &File, mode: Mode, replaced: Option<&Path>) -> io::Result<()> {
    match mode {
        Mode::Fixed(mode) => change_mode(staged, mode),
        Mode::Copied(mode) => {
            inherit(staged, replaced)?;
            unless_refused(change_mode(staged, mode))
        }
        Mode::Preserve { default } => match inherit(staged, replaced)? {
            true => Ok(()),
            false => change_mode(staged, default),
        },
    }
}

fn inherit(staged: &File, replaced: Option<&Path>) -> io::Result<bool> {
    let Some(replaced) = replaced else {
        return Ok(false);
    };
    let existing = match fs::symlink_metadata(replaced) {
        Ok(existing) if existing.is_file() => existing,
        Ok(_) => return Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    let kept = match adopt_owner(staged, &existing)? {
        true => PERMISSION_BITS,
        false => ACCESS_BITS,
    };
    change_mode(staged, existing.mode() & kept)?;
    copy_access_list(replaced, staged)?;
    Ok(true)
}

fn change_mode(staged: &File, mode: u32) -> io::Result<()> {
    staged.set_permissions(Permissions::from_mode(mode))
}

fn adopt_owner(staged: &File, existing: &Metadata) -> io::Result<bool> {
    let own = staged.metadata()?;
    if own.uid() == existing.uid() && own.gid() == existing.gid() {
        return Ok(true);
    }
    let owner = Uid::from_raw(existing.uid());
    let group = Gid::from_raw(existing.gid());
    match rustix::fs::fchown(staged, Some(owner), Some(group)) {
        Ok(()) => Ok(true),
        Err(Errno::PERM) => match rustix::fs::fchown(staged, None, Some(group)) {
            Ok(()) | Err(Errno::PERM) => Ok(false),
            Err(errno) => Err(errno.into()),
        },
        Err(errno) => Err(errno.into()),
    }
}

fn copy_access_list(replaced: &Path, staged: &File) -> io::Result<()> {
    let length = match rustix::fs::lgetxattr(replaced, ACCESS_LIST, &mut [0_u8; 0][..]) {
        Ok(length) => length,
        Err(Errno::NODATA | Errno::NOTSUP) => return Ok(()),
        Err(errno) => return Err(errno.into()),
    };
    let mut list = vec![0; length];
    let length = match rustix::fs::lgetxattr(replaced, ACCESS_LIST, &mut list[..]) {
        Ok(length) => length,
        Err(Errno::NODATA | Errno::NOTSUP) => return Ok(()),
        Err(errno) => return Err(errno.into()),
    };
    match rustix::fs::fsetxattr(staged, ACCESS_LIST, &list[..length], XattrFlags::empty()) {
        Err(Errno::NOTSUP | Errno::PERM) => Ok(()),
        set => set.map_err(io::Error::from),
    }
}
