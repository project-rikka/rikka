use rustc_hash::FxHashMap;

use crate::MEDIA_TYPE_ENTRY;
use crate::error::{Error, Result};
use crate::packed::unpack;
use crate::record::{END_BYTES, End, Entry, Method};
use crate::source::Source;

/// What an archive may hold before any entry is unpacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub max_file_bytes: u64,
    pub max_total_bytes: u64,
    pub max_entries: usize,
}

impl Limits {
    /// The most a ZIP archive holds without ZIP64 records.
    pub const FORMAT: Limits = Limits {
        max_file_bytes: u32::MAX as u64 - 1,
        max_total_bytes: u32::MAX as u64 - 1,
        max_entries: u16::MAX as usize - 1,
    };

    pub(crate) fn check_bytes(actual: u64, allowed: u64) -> Result<()> {
        match actual <= allowed {
            true => Ok(()),
            false => Err(Error::TooLarge { actual, allowed }),
        }
    }
}

/// An open archive whose directory and headers were checked in full.
#[derive(Debug)]
pub struct Archive<S> {
    source: S,
    entries: Vec<Entry>,
    names: FxHashMap<Box<str>, usize>,
}

impl<S: Source> Archive<S> {
    /// Reads the directory and every local header. Entries are unpacked by [`Archive::read`].
    pub fn open(source: S, media_type: &str, limits: &Limits) -> Result<Archive<S>> {
        let file_len = source.len()?;
        Limits::check_bytes(file_len, limits.max_file_bytes)?;
        let end = end_record(&source, file_len)?;
        let count = usize::from(end.entries);
        if count > limits.max_entries {
            return Err(Error::TooManyEntries {
                actual: count,
                allowed: limits.max_entries,
            });
        }
        let entries = directory(&source, end)?;

        let mut names = FxHashMap::default();
        let mut place = 0;
        let mut total = 0;
        for (index, entry) in entries.iter().enumerate() {
            if u64::from(entry.offset) != place {
                return Err(Error::entry(&entry.name, "entries are not back to back"));
            }
            place = entry.end();
            total += entry.len();
            if names
                .insert(entry.name.to_ascii_lowercase().into_boxed_str(), index)
                .is_some()
            {
                return Err(Error::entry(&entry.name, "name is used twice"));
            }
        }
        if place != u64::from(end.directory_offset) {
            return Err(Error::Directory("directory does not follow the last entry"));
        }
        Limits::check_bytes(total, limits.max_total_bytes)?;
        for entry in &entries {
            let expected = entry.local();
            let mut header = vec![0; expected.len()];
            source.read_exact_at(&mut header, u64::from(entry.offset))?;
            if header != expected {
                return Err(Error::entry(&entry.name, "headers disagree"));
            }
        }

        let archive = Archive {
            source,
            entries,
            names,
        };
        archive.check_media_type(media_type)?;
        Ok(archive)
    }

    fn check_media_type(&self, media_type: &str) -> Result<()> {
        let wrong = || Error::MediaType {
            expected: media_type.to_owned(),
        };
        let first = self
            .entries
            .first()
            .filter(|entry| {
                &*entry.name == MEDIA_TYPE_ENTRY
                    && entry.method == Method::Stored
                    && entry.len() == media_type.len() as u64
            })
            .ok_or_else(wrong)?;
        match self.read(first)? == media_type.as_bytes() {
            true => Ok(()),
            false => Err(wrong()),
        }
    }

    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    #[must_use]
    pub fn entry(&self, name: &str) -> Option<&Entry> {
        self.names
            .get(name)
            .map(|&index| &self.entries[index])
            .filter(|entry| &*entry.name == name)
    }

    /// Unpacks an entry and compares it with the length and checksum of its header.
    pub fn read(&self, entry: &Entry) -> Result<Vec<u8>> {
        let mut packed = vec![0; entry.packed_len as usize];
        self.source
            .read_exact_at(&mut packed, entry.data_offset())?;
        unpack(entry, packed)
    }
}

fn end_record(source: &impl Source, file_len: u64) -> Result<End> {
    let offset = file_len
        .checked_sub(END_BYTES as u64)
        .ok_or(Error::NoEndRecord)?;
    let mut bytes = [0; END_BYTES];
    source.read_exact_at(&mut bytes, offset)?;
    End::decode(&bytes)
        .filter(|end| u64::from(end.directory_offset) + u64::from(end.directory_len) == offset)
        .ok_or(Error::NoEndRecord)
}

fn directory(source: &impl Source, end: End) -> Result<Vec<Entry>> {
    let mut bytes = vec![0; end.directory_len as usize];
    source.read_exact_at(&mut bytes, u64::from(end.directory_offset))?;
    let mut rest = &bytes[..];
    let mut entries = Vec::with_capacity(usize::from(end.entries));
    for _ in 0..end.entries {
        let (entry, length) = Entry::from_central(rest)?;
        rest = &rest[length..];
        entries.push(entry);
    }
    match rest.is_empty() {
        true => Ok(entries),
        false => Err(Error::Directory("directory is longer than its records")),
    }
}
