use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::Path;

use rustix::fs::{Gid, Uid, XattrFlags};
use rustix::io::Errno;

use crate::replace::{Mode, PERMISSION_BITS};

const ACCESS_LIST: &str = "system.posix_acl_access";

pub(crate) fn apply(staging: &Path, mode: Mode, target: &Path) -> io::Result<()> {
    let default = match mode {
        Mode::Fixed(mode) => return set_mode(staging, mode),
        Mode::Preserve { default } => default,
    };
    match fs::metadata(target) {
        Ok(existing) => preserve(staging, target, &existing),
        Err(error) if error.kind() == io::ErrorKind::NotFound => set_mode(staging, default),
        Err(error) => Err(error),
    }
}

fn preserve(staging: &Path, target: &Path, existing: &Metadata) -> io::Result<()> {
    adopt_owner(staging, existing)?;
    set_mode(staging, existing.mode() & PERMISSION_BITS)?;
    copy_access_list(target, staging)
}

fn set_mode(staging: &Path, mode: u32) -> io::Result<()> {
    fs::set_permissions(staging, Permissions::from_mode(mode))
}

fn adopt_owner(staging: &Path, existing: &Metadata) -> io::Result<()> {
    let staged = fs::metadata(staging)?;
    if staged.uid() == existing.uid() && staged.gid() == existing.gid() {
        return Ok(());
    }
    let owner = Uid::from_raw(existing.uid());
    let group = Gid::from_raw(existing.gid());
    match rustix::fs::chown(staging, Some(owner), Some(group)) {
        Err(Errno::PERM) => match rustix::fs::chown(staging, None, Some(group)) {
            Err(Errno::PERM) => Ok(()),
            changed => changed.map_err(io::Error::from),
        },
        changed => changed.map_err(io::Error::from),
    }
}

fn copy_access_list(target: &Path, staging: &Path) -> io::Result<()> {
    let length = match rustix::fs::getxattr(target, ACCESS_LIST, &mut [0_u8; 0][..]) {
        Ok(length) => length,
        Err(Errno::NODATA | Errno::NOTSUP) => return Ok(()),
        Err(errno) => return Err(errno.into()),
    };
    let mut list = vec![0; length];
    let length = match rustix::fs::getxattr(target, ACCESS_LIST, &mut list[..]) {
        Ok(length) => length,
        Err(Errno::NODATA | Errno::NOTSUP) => return Ok(()),
        Err(errno) => return Err(errno.into()),
    };
    match rustix::fs::setxattr(staging, ACCESS_LIST, &list[..length], XattrFlags::empty()) {
        Err(Errno::NOTSUP | Errno::PERM) => Ok(()),
        set => set.map_err(io::Error::from),
    }
}
