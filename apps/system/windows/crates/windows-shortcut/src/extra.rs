use crate::bytes::{c_string, slice_at, u32_at, wide_string};
use crate::error::{Error, Result};
use crate::text::Text;

const SIGNATURE: usize = 4;
const BLOCK_HEADER: usize = 8;
const ENVIRONMENT_VARIABLE: u32 = 0xa000_0001;
const ICON_ENVIRONMENT: u32 = 0xa000_0007;
const KNOWN_FOLDER: u32 = 0xa000_000b;
const ENVIRONMENT_BLOCK_SIZE: usize = 0x314;
const ANSI_TARGET: std::ops::Range<usize> = 8..268;
const WIDE_TARGET: std::ops::Range<usize> = 268..788;
const KNOWN_FOLDER_BLOCK_SIZE: usize = 0x1c;
const GUID_BYTES: usize = 16;

pub(crate) struct KnownFolder {
    pub id: String,
    pub offset: usize,
}

#[derive(Default)]
pub(crate) struct ExtraData<'a> {
    pub environment_target: Option<Text<'a>>,
    pub icon_environment: Option<Text<'a>>,
    pub known_folder: Option<KnownFolder>,
}

pub(crate) fn read(data: &[u8], at: usize) -> Result<ExtraData<'_>> {
    let mut extra = ExtraData::default();
    let mut at = at;
    while let Some(size) = u32_at(data, at).map(|size| size as usize) {
        if size < 4 {
            break;
        }
        if size < BLOCK_HEADER {
            return Err(Error::Damaged { what: "extra data" });
        }
        let block = slice_at(data, at, size).ok_or(Error::Truncated { what: "extra data" })?;
        match u32_at(block, SIGNATURE) {
            Some(ENVIRONMENT_VARIABLE) => extra.environment_target = environment_text(block),
            Some(ICON_ENVIRONMENT) => extra.icon_environment = environment_text(block),
            Some(KNOWN_FOLDER) => extra.known_folder = known_folder(block),
            _ => {}
        }
        at += size;
    }
    Ok(extra)
}

fn environment_text(block: &[u8]) -> Option<Text<'_>> {
    if block.len() < ENVIRONMENT_BLOCK_SIZE {
        return None;
    }
    let wide = wide_string(block.get(WIDE_TARGET)?, 0).filter(|text| !text.is_empty());
    match wide {
        Some(text) => Some(Text::Wide(text)),
        None => c_string(block.get(ANSI_TARGET)?, 0)
            .filter(|bytes| !bytes.is_empty())
            .map(Text::Ansi),
    }
}

fn known_folder(block: &[u8]) -> Option<KnownFolder> {
    if block.len() < KNOWN_FOLDER_BLOCK_SIZE {
        return None;
    }
    let guid = slice_at(block, BLOCK_HEADER, GUID_BYTES)?;
    Some(KnownFolder {
        id: format_guid(guid)?,
        offset: u32_at(block, BLOCK_HEADER + GUID_BYTES)? as usize,
    })
}

fn format_guid(bytes: &[u8]) -> Option<String> {
    let first = u32::from_le_bytes(*bytes.first_chunk()?);
    let second = u16::from_le_bytes(*bytes.get(4..)?.first_chunk()?);
    let third = u16::from_le_bytes(*bytes.get(6..)?.first_chunk()?);
    let tail = bytes.get(8..16)?;
    Some(format!(
        "{first:08X}-{second:04X}-{third:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6], tail[7]
    ))
}
