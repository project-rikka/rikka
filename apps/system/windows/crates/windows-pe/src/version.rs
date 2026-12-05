use std::fmt;

use crate::bytes::{u16_at, u32_at, utf16_until_nul};
use crate::error::{Error, Result};

const ROOT_KEY: &str = "VS_VERSION_INFO";
const STRING_FILE_INFO: &str = "StringFileInfo";
const FIXED_SIGNATURE: u32 = 0xfeef_04bd;
const FIXED_SIZE: usize = 52;
const BLOCK_HEADER: usize = 6;
const TEXT_TYPE: u16 = 1;
const ENGLISH_US: u16 = 0x0409;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FileVersion {
    pub major: u16,
    pub minor: u16,
    pub build: u16,
    pub revision: u16,
}

impl FileVersion {
    fn from_parts(most: u32, least: u32) -> FileVersion {
        FileVersion {
            major: (most >> 16) as u16,
            minor: most as u16,
            build: (least >> 16) as u16,
            revision: least as u16,
        }
    }
}

impl fmt::Display for FileVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "{}.{}.{}.{}",
            self.major, self.minor, self.build, self.revision
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StringTable {
    pub language: u16,
    pub code_page: u16,
    pub strings: Vec<(String, String)>,
}

impl StringTable {
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.strings
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VersionInfo {
    pub file_version: Option<FileVersion>,
    pub product_version: Option<FileVersion>,
    pub tables: Vec<StringTable>,
}

impl VersionInfo {
    pub(crate) fn parse(data: &[u8]) -> Result<VersionInfo> {
        let root = Block::at(data, 0).ok_or(Error::VersionInfo)?;
        if root.key != ROOT_KEY {
            return Err(Error::VersionInfo);
        }
        let (file_version, product_version) = fixed_versions(root.value).unzip();
        let mut tables = Vec::new();
        for info in root.children(data) {
            if info.key != STRING_FILE_INFO {
                continue;
            }
            for table in info.children(data) {
                tables.push(read_table(data, &table));
            }
        }
        Ok(VersionInfo {
            file_version,
            product_version,
            tables,
        })
    }

    #[must_use]
    pub fn table(&self) -> Option<&StringTable> {
        self.tables
            .iter()
            .find(|table| table.language == ENGLISH_US)
            .or_else(|| self.tables.first())
    }

    #[must_use]
    pub fn string(&self, key: &str) -> Option<&str> {
        self.table()?.get(key)
    }

    #[must_use]
    pub fn product_name(&self) -> Option<&str> {
        self.string("ProductName")
    }

    #[must_use]
    pub fn file_description(&self) -> Option<&str> {
        self.string("FileDescription")
    }

    #[must_use]
    pub fn company_name(&self) -> Option<&str> {
        self.string("CompanyName")
    }

    #[must_use]
    pub fn product_version_text(&self) -> Option<&str> {
        self.string("ProductVersion")
    }

    #[must_use]
    pub fn file_version_text(&self) -> Option<&str> {
        self.string("FileVersion")
    }

    #[must_use]
    pub fn original_filename(&self) -> Option<&str> {
        self.string("OriginalFilename")
    }
}

fn fixed_versions(value: &[u8]) -> Option<(FileVersion, FileVersion)> {
    if value.len() < FIXED_SIZE || u32_at(value, 0)? != FIXED_SIGNATURE {
        return None;
    }
    Some((
        FileVersion::from_parts(u32_at(value, 8)?, u32_at(value, 12)?),
        FileVersion::from_parts(u32_at(value, 16)?, u32_at(value, 20)?),
    ))
}

fn read_table(data: &[u8], table: &Block<'_>) -> StringTable {
    let digits = |range: std::ops::Range<usize>| {
        table
            .key
            .get(range)
            .and_then(|text| u16::from_str_radix(text, 16).ok())
            .unwrap_or(0)
    };
    StringTable {
        language: digits(0..4),
        code_page: digits(4..8),
        strings: table
            .children(data)
            .filter(|entry| entry.kind == TEXT_TYPE)
            .map(|entry| (entry.key, utf16_until_nul(entry.value)))
            .collect(),
    }
}

struct Block<'a> {
    key: String,
    kind: u16,
    value: &'a [u8],
    children_start: usize,
    end: usize,
}

impl<'a> Block<'a> {
    fn at(data: &'a [u8], offset: usize) -> Option<Block<'a>> {
        let length = usize::from(u16_at(data, offset)?);
        let value_length = usize::from(u16_at(data, offset + 2)?);
        let kind = u16_at(data, offset + 4)?;
        if length < BLOCK_HEADER {
            return None;
        }
        let end = offset.checked_add(length)?.min(data.len());
        let key_bytes = data.get(offset + BLOCK_HEADER..end)?;
        let key = utf16_until_nul(key_bytes);
        let key_end = offset + BLOCK_HEADER + (key.encode_utf16().count() + 1) * 2;
        let value_start = align(key_end).min(end);
        let value_size = match kind {
            TEXT_TYPE => value_length.saturating_mul(2),
            _ => value_length,
        };
        let value_end = value_start.saturating_add(value_size).min(end);
        Some(Block {
            key,
            kind,
            value: data.get(value_start..value_end)?,
            children_start: align(value_end).min(end),
            end,
        })
    }

    fn children<'d>(&self, data: &'d [u8]) -> Children<'d> {
        Children {
            data: &data[..self.end],
            offset: self.children_start,
        }
    }
}

struct Children<'d> {
    data: &'d [u8],
    offset: usize,
}

impl<'d> Iterator for Children<'d> {
    type Item = Block<'d>;

    fn next(&mut self) -> Option<Block<'d>> {
        let block = Block::at(self.data, self.offset)?;
        self.offset = align(block.end);
        Some(block)
    }
}

fn align(offset: usize) -> usize {
    offset.saturating_add(3) & !3
}
