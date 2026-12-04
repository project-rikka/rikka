use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};

const IMMUTABLE_STORE: &str = "/nix/store";

pub(super) fn mappable(path: &Path) -> io::Result<Option<PathBuf>> {
    let resolved = fs::canonicalize(path)?;
    Ok(resolved.starts_with(IMMUTABLE_STORE).then_some(resolved))
}

pub(super) fn map(file: &File, len: usize) -> io::Result<NonNull<u8>> {
    let start = unsafe {
        mmap(
            std::ptr::null_mut(),
            len,
            ProtFlags::READ,
            MapFlags::PRIVATE,
            file,
            0,
        )
    }?;
    NonNull::new(start.cast::<u8>()).ok_or_else(|| io::Error::other("mmap returned a null mapping"))
}

pub(super) unsafe fn unmap(start: NonNull<u8>, len: usize) {
    let _ = unsafe { munmap(start.as_ptr().cast(), len) };
}

pub(crate) fn sealed(path: &Path) -> bool {
    fs::canonicalize(path).is_ok_and(|resolved| resolved.starts_with(IMMUTABLE_STORE))
}
