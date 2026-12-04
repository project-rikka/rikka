#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use rikka_sync::{Mutex, MutexGuard};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::OnceLock;

#[cfg(unix)]
pub(crate) use unix::sealed;
#[cfg(unix)]
use unix::{map, mappable, unmap};
#[cfg(windows)]
pub(crate) use windows::sealed;
#[cfg(windows)]
use windows::{map, mappable, unmap};

use crate::discovery::stamp::FileStamp;

#[derive(Debug)]
pub(crate) enum FontData {
    Mapped(Mapping),
    Owned(Box<[u8]>),
}

#[derive(Debug)]
pub(crate) struct Mapping {
    start: NonNull<u8>,
    len: usize,
}

unsafe impl Send for Mapping {}
unsafe impl Sync for Mapping {}

impl FontData {
    pub(crate) fn open(path: &Path) -> io::Result<(Self, FileStamp)> {
        match mappable(path)? {
            Some(immutable) => {
                Mapping::open(&immutable).map(|(mapping, stamp)| (Self::Mapped(mapping), stamp))
            }
            None => read_owned(path).map(|(bytes, stamp)| (Self::Owned(bytes), stamp)),
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Mapped(mapping) => mapping.bytes(),
            Self::Owned(bytes) => bytes,
        }
    }

    fn leak(self) -> &'static [u8] {
        match self {
            Self::Mapped(mapping) => mapping.leak(),
            Self::Owned(bytes) => Box::leak(bytes),
        }
    }
}

impl Mapping {
    fn open(path: &Path) -> io::Result<(Self, FileStamp)> {
        let file = File::open(path)?;
        let stamp = FileStamp::of_file(&file)?;
        let len = font_len(&stamp)?;
        let start = map(&file, len)?;
        Ok((Self { start, len }, stamp))
    }

    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.len) }
    }

    fn leak(self) -> &'static [u8] {
        let bytes = unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.len) };
        std::mem::forget(self);
        bytes
    }
}

impl Drop for Mapping {
    fn drop(&mut self) {
        unsafe { unmap(self.start, self.len) };
    }
}

fn font_len(stamp: &FileStamp) -> io::Result<usize> {
    usize::try_from(stamp.size)
        .ok()
        .filter(|&len| len > 0)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "font file is empty"))
}

fn read_owned(path: &Path) -> io::Result<(Box<[u8]>, FileStamp)> {
    let file = File::open(path)?;
    let stamp = FileStamp::of_file(&file)?;
    let len = font_len(&stamp)?;
    let mut bytes = Vec::with_capacity(len);
    (&file).take(stamp.size + 1).read_to_end(&mut bytes)?;
    if bytes.len() != len || !FileStamp::of_file(&file)?.same_content(&stamp) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "font file changed while it was read",
        ));
    }
    Ok((bytes.into_boxed_slice(), stamp))
}

fn registry() -> MutexGuard<'static, HashMap<FileStamp, &'static [u8]>> {
    static LOADED: OnceLock<Mutex<HashMap<FileStamp, &'static [u8]>>> = OnceLock::new();
    LOADED.get_or_init(Mutex::default).lock()
}

pub(crate) fn file_bytes(path: &Path, expected: &FileStamp) -> Option<&'static [u8]> {
    if let Some(&bytes) = registry().get(expected) {
        return Some(bytes);
    }
    let (data, stamp) = FontData::open(path).ok()?;
    if !stamp.same_content(expected) {
        return None;
    }
    Some(*registry().entry(*expected).or_insert_with(|| data.leak()))
}

pub fn font_bytes(path: &Path) -> io::Result<&'static [u8]> {
    let (data, stamp) = FontData::open(path)?;
    Ok(*registry().entry(stamp).or_insert_with(|| data.leak()))
}
