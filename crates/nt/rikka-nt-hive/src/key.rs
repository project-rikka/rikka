use rikka_encoding::from_utf16_bytes_lossy;
use std::borrow::Cow;

use crate::hive::{Cells, field, u16_at, u32_at};
use crate::{Error, Result};

pub(crate) const NAME_IS_LATIN: u16 = 0x20;
pub(crate) const VALUE_NAME_IS_LATIN: u16 = 1;
pub(crate) const DATA_IS_INLINE: u32 = 0x8000_0000;
pub(crate) const BIG_DATA_FROM: usize = 16_344;
const SUBKEY_LIST_LIMIT: usize = 4;

/// A name as the registry compares it.
pub fn folded(name: &str) -> String {
    if name.is_ascii() {
        name.to_ascii_uppercase()
    } else {
        name.chars().flat_map(char::to_uppercase).collect()
    }
}

fn is_called(bytes: &[u8], is_latin: bool, folded_name: &str) -> bool {
    if is_latin && bytes.is_ascii() {
        bytes.eq_ignore_ascii_case(folded_name.as_bytes())
    } else {
        folded(&text(bytes, is_latin)) == folded_name
    }
}

fn text(bytes: &[u8], is_latin: bool) -> String {
    if is_latin {
        return bytes.iter().map(|&byte| char::from(byte)).collect();
    }
    from_utf16_bytes_lossy(bytes)
}

fn value_name(cell: &[u8]) -> Result<(&[u8], bool)> {
    let len = usize::from(u16_at(cell, 2)?);
    let name = cell.get(0x14..0x14 + len).ok_or(Error::Bounds)?;
    Ok((name, u16_at(cell, 0x10)? & VALUE_NAME_IS_LATIN != 0))
}

pub(crate) fn name_hash(folded_name: &str) -> u32 {
    folded_name.encode_utf16().fold(0u32, |hash, unit| {
        hash.wrapping_mul(37).wrapping_add(unit.into())
    })
}

#[derive(Clone, Copy, Debug)]
struct Wanted<'a> {
    name: &'a str,
    hash: u32,
}

/// A key of a hive.
#[derive(Clone, Copy, Debug)]
pub struct Key<'a> {
    cells: Cells<'a>,
    cell: &'a [u8],
    offset: u32,
}

/// A value of a key.
#[derive(Clone, Debug)]
pub struct Value<'a> {
    pub name: String,
    pub kind: u32,
    pub data: Cow<'a, [u8]>,
}

impl<'a> Key<'a> {
    pub(crate) fn new(cells: Cells<'a>, offset: u32) -> Result<Self> {
        let cell = cells.get(offset)?;
        match field(cell, 0)? {
            [b'n', b'k'] => Ok(Self {
                cells,
                cell,
                offset,
            }),
            other => Err(Error::Cell(other)),
        }
    }

    /// Where the key lies in its hive.
    pub fn offset(&self) -> u32 {
        self.offset
    }

    pub fn name(&self) -> Result<String> {
        let (bytes, is_latin) = self.stored_name()?;
        Ok(text(bytes, is_latin))
    }

    fn stored_name(&self) -> Result<(&'a [u8], bool)> {
        let len = usize::from(u16_at(self.cell, 0x48)?);
        let bytes = self.cell.get(0x4c..0x4c + len).ok_or(Error::Bounds)?;
        Ok((bytes, u16_at(self.cell, 2)? & NAME_IS_LATIN != 0))
    }

    /// The class the key was made with, if any.
    pub fn class(&self) -> Result<Option<String>> {
        const NONE: u32 = u32::MAX;
        let offset = u32_at(self.cell, 0x30)?;
        let len = usize::from(u16_at(self.cell, 0x4a)?);
        if offset == NONE || len == 0 {
            return Ok(None);
        }
        let cell = self.cells.get(offset)?;
        let bytes = cell.get(..len).ok_or(Error::Bounds)?;
        Ok(Some(text(bytes, false)))
    }

    /// Who may use the key: a self-relative security descriptor.
    pub fn security(&self) -> Result<Option<&'a [u8]>> {
        const NONE: u32 = u32::MAX;
        const LEN_AT: usize = 0x10;
        const DESCRIPTOR_AT: usize = 0x14;
        let offset = u32_at(self.cell, 0x2c)?;
        if offset == NONE {
            return Ok(None);
        }
        let cell = self.cells.get(offset)?;
        match field(cell, 0)? {
            [b's', b'k'] => {}
            other => return Err(Error::Cell(other)),
        }
        let len = u32_at(cell, LEN_AT)? as usize;
        let descriptor = cell.get(DESCRIPTOR_AT..).and_then(|rest| rest.get(..len));
        descriptor.map(Some).ok_or(Error::Bounds)
    }

    /// When the key last changed, in 100 ns units since 1601.
    pub fn written(&self) -> Result<u64> {
        field(self.cell, 4).map(u64::from_le_bytes)
    }

    /// The key called `name` directly below this one.
    pub fn subkey(&self, name: &str) -> Result<Option<Self>> {
        if u32_at(self.cell, 0x14)? == 0 {
            return Ok(None);
        }
        let name = folded(name);
        let wanted = Wanted {
            hash: name_hash(&name),
            name: &name,
        };
        self.find_subkey(u32_at(self.cell, 0x1c)?, 0, wanted)
    }

    fn find_subkey(&self, list: u32, depth: usize, wanted: Wanted<'_>) -> Result<Option<Self>> {
        let cell = self.cells.get(list)?;
        let count = usize::from(u16_at(cell, 2)?);
        let entries = cell.get(4..).unwrap_or_default();
        let check = |offset: u32| -> Result<Option<Self>> {
            let key = Self::new(self.cells, offset)?;
            let (bytes, is_latin) = key.stored_name()?;
            Ok(is_called(bytes, is_latin, wanted.name).then_some(key))
        };
        match field(cell, 0)? {
            [b'l', b'h'] => {
                let hash = wanted.hash.to_le_bytes();
                let entries = entries.as_chunks::<8>().0;
                let entries = entries.get(..count).ok_or(Error::Bounds)?;
                let mut alike = entries.iter().filter(|entry| entry[4..] == hash);
                alike.find_map(|entry| check(u32_at(entry, 0).ok()?).transpose())
            }
            [b'l', b'f'] => {
                let entries = entries.as_chunks::<8>().0;
                let entries = entries.get(..count).ok_or(Error::Bounds)?;
                let mut entries = entries.iter();
                entries.find_map(|entry| check(u32_at(entry, 0).ok()?).transpose())
            }
            [b'l', b'i'] => {
                let entries = entries.as_chunks::<4>().0;
                let entries = entries.get(..count).ok_or(Error::Bounds)?;
                let mut entries = entries.iter();
                entries.find_map(|entry| check(u32::from_le_bytes(*entry)).transpose())
            }
            [b'r', b'i'] if depth < SUBKEY_LIST_LIMIT => {
                let lists = entries.as_chunks::<4>().0;
                let mut lists = lists.get(..count).ok_or(Error::Bounds)?.iter();
                lists.find_map(|list| {
                    let list = u32::from_le_bytes(*list);
                    self.find_subkey(list, depth + 1, wanted).transpose()
                })
            }
            other => return Err(Error::Cell(other)),
        }
        .transpose()
    }

    /// The keys directly below this one, in the order the hive sorts them.
    pub fn subkeys(&self) -> Result<Vec<Self>> {
        let count = u32_at(self.cell, 0x14)? as usize;
        let mut keys = Vec::new();
        if count > 0 {
            self.each_subkey(u32_at(self.cell, 0x1c)?, 0, &mut |offset| {
                keys.push(Self::new(self.cells, offset)?);
                Ok(())
            })?;
        }
        Ok(keys)
    }

    fn each_subkey(
        &self,
        list: u32,
        depth: usize,
        visit: &mut dyn FnMut(u32) -> Result<()>,
    ) -> Result<()> {
        let cell = self.cells.get(list)?;
        let count = usize::from(u16_at(cell, 2)?);
        match field(cell, 0)? {
            [b'l', b'h' | b'f'] => {
                for at in (4..4 + count * 8).step_by(8) {
                    visit(u32_at(cell, at)?)?;
                }
            }
            [b'l', b'i'] => {
                for at in (4..4 + count * 4).step_by(4) {
                    visit(u32_at(cell, at)?)?;
                }
            }
            [b'r', b'i'] if depth < SUBKEY_LIST_LIMIT => {
                for at in (4..4 + count * 4).step_by(4) {
                    self.each_subkey(u32_at(cell, at)?, depth + 1, visit)?;
                }
            }
            other => return Err(Error::Cell(other)),
        }
        Ok(())
    }

    /// The values of this key, in the order they were made.
    pub fn values(&self) -> Result<Vec<Value<'a>>> {
        let count = u32_at(self.cell, 0x24)? as usize;
        if count == 0 {
            return Ok(Vec::new());
        }
        let list = self.cells.get(u32_at(self.cell, 0x28)?)?;
        (0..count.min(list.len() / 4))
            .map(|index| self.value_at(u32_at(list, index * 4)?))
            .collect()
    }

    /// The value called `name`, whatever its case is.
    pub fn value(&self, name: &str) -> Result<Option<Value<'a>>> {
        let name = folded(name);
        let count = u32_at(self.cell, 0x24)? as usize;
        if count == 0 {
            return Ok(None);
        }
        let list = self.cells.get(u32_at(self.cell, 0x28)?)?;
        for index in 0..count.min(list.len() / 4) {
            let offset = u32_at(list, index * 4)?;
            let (bytes, is_latin) = value_name(self.cells.get(offset)?)?;
            if is_called(bytes, is_latin, &name) {
                return self.value_at(offset).map(Some);
            }
        }
        Ok(None)
    }

    fn value_at(&self, offset: u32) -> Result<Value<'a>> {
        let cell = self.cells.get(offset)?;
        let signature = field(cell, 0)?;
        if signature != *b"vk" {
            return Err(Error::Cell(signature));
        }
        let (name, is_latin) = value_name(cell)?;
        let size = u32_at(cell, 4)?;
        let data = if size & DATA_IS_INLINE != 0 {
            let len = (size & !DATA_IS_INLINE) as usize;
            Cow::Borrowed(cell.get(8..8 + len.min(4)).ok_or(Error::Bounds)?)
        } else if size == 0 {
            Cow::Borrowed(&[][..])
        } else {
            self.data(u32_at(cell, 8)?, size as usize)?
        };
        Ok(Value {
            name: text(name, is_latin),
            kind: u32_at(cell, 0xc)?,
            data,
        })
    }

    fn data(&self, offset: u32, len: usize) -> Result<Cow<'a, [u8]>> {
        let cell = self.cells.get(offset)?;
        if len <= BIG_DATA_FROM || !cell.starts_with(b"db") {
            return cell.get(..len).map(Cow::Borrowed).ok_or(Error::Bounds);
        }
        let count = usize::from(u16_at(cell, 2)?);
        let segments = self.cells.get(u32_at(cell, 4)?)?;
        let mut data = Vec::new();
        for index in 0..count {
            let segment = self.cells.get(u32_at(segments, index * 4)?)?;
            let wanted = len.saturating_sub(data.len()).min(BIG_DATA_FROM);
            data.extend(segment.get(..wanted).ok_or(Error::Bounds)?);
        }
        if data.len() == len {
            Ok(Cow::Owned(data))
        } else {
            Err(Error::Bounds)
        }
    }
}
