#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

use rikka_sync::{Mutex, MutexGuard};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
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

const COLLECTION: &[u8; 4] = b"ttcf";
const DIRECTORY_HEADER: usize = 12;
const TABLE_RECORD: usize = 16;
const MOST_READ_PER_BYTE: usize = 8;
const DESCRIBING_TABLES: [&[u8; 4]; 13] = [
    b"head", b"maxp", b"hhea", b"OS/2", b"name", b"cmap", b"post", b"fvar", b"avar", b"STAT",
    b"GDEF", b"GSUB", b"GPOS",
];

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

    pub(crate) fn open_description(path: &Path) -> io::Result<(Self, FileStamp)> {
        match mappable(path)? {
            Some(immutable) => {
                Mapping::open(&immutable).map(|(mapping, stamp)| (Self::Mapped(mapping), stamp))
            }
            None => read_description(path).map(|(bytes, stamp)| (Self::Owned(bytes), stamp)),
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

fn read_description(path: &Path) -> io::Result<(Box<[u8]>, FileStamp)> {
    let mut file = File::open(path)?;
    let stamp = FileStamp::of_file(&file)?;
    let len = font_len(&stamp)?;
    let mut bytes = vec![0u8; len].into_boxed_slice();
    let mut sparse = Sparse {
        left: len.saturating_mul(MOST_READ_PER_BYTE),
        file: &mut file,
        bytes: &mut bytes,
        filled: HashSet::new(),
    };
    sparse.fill(0, DIRECTORY_HEADER)?;
    let directories: Vec<usize> = if sparse.bytes.starts_with(COLLECTION) {
        let count = sparse.u32_at(8);
        sparse.fill(DIRECTORY_HEADER, count.saturating_mul(4))?;
        (0..count.min(len / 4))
            .map(|face| sparse.u32_at(DIRECTORY_HEADER + face * 4))
            .collect()
    } else {
        vec![0]
    };
    for directory in directories {
        sparse.fill(directory, DIRECTORY_HEADER)?;
        let tables = sparse.u16_at(directory + 4);
        let records = directory + DIRECTORY_HEADER;
        sparse.fill(records, tables * TABLE_RECORD)?;
        for table in 0..tables {
            let record = records + table * TABLE_RECORD;
            let tag = sparse.bytes.get(record..record + 4);
            if tag.is_some_and(|tag| DESCRIBING_TABLES.iter().any(|wanted| tag == *wanted)) {
                let (offset, length) = (sparse.u32_at(record + 8), sparse.u32_at(record + 12));
                sparse.fill(offset, length)?;
            }
        }
    }
    if !FileStamp::of_file(&file)?.same_content(&stamp) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "font file changed while it was read",
        ));
    }
    Ok((bytes, stamp))
}

struct Sparse<'a> {
    left: usize,
    filled: HashSet<(usize, usize)>,
    file: &'a mut File,
    bytes: &'a mut [u8],
}

impl Sparse<'_> {
    fn fill(&mut self, offset: usize, length: usize) -> io::Result<()> {
        let end = offset.saturating_add(length).min(self.bytes.len());
        if offset >= end || !self.filled.insert((offset, end)) {
            return Ok(());
        }
        self.left = self.left.checked_sub(end - offset).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "font tables overlap too often")
        })?;
        self.file.seek(SeekFrom::Start(offset as u64))?;
        self.file.read_exact(&mut self.bytes[offset..end])
    }

    fn u16_at(&self, offset: usize) -> usize {
        self.bytes.get(offset..offset + 2).map_or(0, |bytes| {
            usize::from(u16::from_be_bytes([bytes[0], bytes[1]]))
        })
    }

    fn u32_at(&self, offset: usize) -> usize {
        self.bytes.get(offset..offset + 4).map_or(0, |bytes| {
            u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize
        })
    }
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
