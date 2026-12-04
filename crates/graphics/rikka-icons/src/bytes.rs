use std::fs::File;
use std::io;
use std::path::Path;
use std::ptr::NonNull;

use rustix::mm::{MapFlags, ProtFlags, mmap, munmap};

const IMMUTABLE_STORE: &str = "/nix/store";

pub(crate) enum Bytes {
    Mapped { start: NonNull<u8>, len: usize },
    Owned(Box<[u8]>),
}

unsafe impl Send for Bytes {}
unsafe impl Sync for Bytes {}

impl Bytes {
    pub(crate) fn read(path: &Path) -> io::Result<Bytes> {
        if !std::fs::canonicalize(path)?.starts_with(IMMUTABLE_STORE) {
            return Ok(Bytes::Owned(std::fs::read(path)?.into_boxed_slice()));
        }
        let file = File::open(path)?;
        let len = usize::try_from(file.metadata()?.len()).map_err(io::Error::other)?;
        if len == 0 {
            return Ok(Bytes::Owned(Box::default()));
        }
        let start = unsafe {
            mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ,
                MapFlags::PRIVATE,
                &file,
                0,
            )
        }?;
        let start = NonNull::new(start.cast::<u8>())
            .ok_or_else(|| io::Error::other("mmap returned a null mapping"))?;
        Ok(Bytes::Mapped { start, len })
    }

    pub(crate) fn as_slice(&self) -> &[u8] {
        match self {
            Bytes::Mapped { start, len } => unsafe {
                std::slice::from_raw_parts(start.as_ptr(), *len)
            },
            Bytes::Owned(bytes) => bytes,
        }
    }
}

impl Drop for Bytes {
    fn drop(&mut self) {
        if let Bytes::Mapped { start, len } = *self {
            let _ = unsafe { munmap(start.as_ptr().cast(), len) };
        }
    }
}
