use std::io::Write;

use rustc_hash::FxHashSet;

use crate::MEDIA_TYPE_ENTRY;
use crate::archive::Limits;
use crate::error::{Error, Result};
use crate::packed::Packed;
use crate::record::{CENTRAL_BYTES, END_BYTES, End, Entry};

/// Writes entries in the order they are added. Equal entries give equal files.
#[derive(Debug)]
pub struct Writer<W> {
    out: W,
    place: u64,
    total: u64,
    directory_len: u64,
    entries: Vec<Entry>,
    names: FxHashSet<String>,
}

impl<W: Write> Writer<W> {
    pub fn new(out: W, media_type: &str) -> Result<Writer<W>> {
        let mut writer = Writer {
            out,
            place: 0,
            total: 0,
            directory_len: 0,
            entries: Vec::new(),
            names: FxHashSet::default(),
        };
        writer.add(MEDIA_TYPE_ENTRY, &Packed::stored(media_type.as_bytes()))?;
        Ok(writer)
    }

    pub fn add(&mut self, name: &str, packed: &Packed<'_>) -> Result<()> {
        crate::name::check(name)?;
        if !self.names.insert(name.to_ascii_lowercase()) {
            return Err(Error::entry(name, "name is used twice"));
        }
        if self.entries.len() == Limits::FORMAT.max_entries {
            return Err(Error::TooManyEntries {
                actual: self.entries.len() + 1,
                allowed: Limits::FORMAT.max_entries,
            });
        }
        self.total += packed.len as u64;
        self.directory_len += (CENTRAL_BYTES + name.len()) as u64;
        Limits::check_bytes(self.total, Limits::FORMAT.max_total_bytes)?;
        let too_large = |actual| Error::TooLarge {
            actual,
            allowed: Limits::FORMAT.max_file_bytes,
        };
        let entry = Entry {
            name: name.into(),
            method: packed.method,
            crc32: packed.crc32,
            packed_len: u32::try_from(packed.data.len())
                .map_err(|_| too_large(packed.data.len() as u64))?,
            len: packed.len as u32,
            offset: u32::try_from(self.place).map_err(|_| too_large(self.place))?,
        };
        Limits::check_bytes(
            entry.end() + self.directory_len + END_BYTES as u64,
            Limits::FORMAT.max_file_bytes,
        )?;
        self.out.write_all(&entry.local())?;
        self.out.write_all(&packed.data)?;
        self.place = entry.end();
        self.entries.push(entry);
        Ok(())
    }

    /// Writes the directory and hands the output back.
    pub fn finish(mut self) -> Result<W> {
        for entry in &self.entries {
            self.out.write_all(&entry.central())?;
        }
        let end = End {
            entries: self.entries.len() as u16,
            directory_len: self.directory_len as u32,
            directory_offset: self.place as u32,
        };
        self.out.write_all(&end.encode())?;
        self.out.flush()?;
        Ok(self.out)
    }
}
