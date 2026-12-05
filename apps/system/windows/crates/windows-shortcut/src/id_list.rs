use crate::bytes::{c_string, slice_at, u16_at, wide_string};
use crate::error::{Error, Result};
use crate::text::Text;

const ITEM_CLASS_MASK: u8 = 0x70;
const CLASS_ROOT: u8 = 0x10;
const CLASS_VOLUME: u8 = 0x20;
const CLASS_FILE_ENTRY: u8 = 0x30;
const UNICODE_NAME: u8 = 0x04;
const FILE_ENTRY_NAME: usize = 12;
const VOLUME_NAME: usize = 1;
const EXTENSION_SIGNATURE: [u8; 4] = [0x04, 0x00, 0xef, 0xbe];
const EXTENSION_HEADER: usize = 4;
const EXTENSION_LONG_NAME_OFFSET: usize = 16;
const EXTENSION_MIN_NAME: usize = 18;

pub(crate) struct Item<'a> {
    pub offset: usize,
    pub data: &'a [u8],
}

pub(crate) enum Entry<'a> {
    Root,
    Drive(Text<'a>),
    Name(Text<'a>),
    Other,
}

pub(crate) struct Segment<'a> {
    pub offset: usize,
    pub entry: Entry<'a>,
}

pub(crate) fn read(data: &[u8], at: usize) -> Result<(Vec<Item<'_>>, usize)> {
    let size = usize::from(u16_at(data, at).ok_or(Error::Truncated {
        what: "link target id list",
    })?);
    let list = slice_at(data, at + 2, size).ok_or(Error::Truncated {
        what: "link target id list",
    })?;
    let mut items = Vec::new();
    let mut offset = 0;
    while let Some(item_size) = u16_at(list, offset).map(usize::from) {
        if item_size == 0 {
            break;
        }
        let damaged = Error::Damaged {
            what: "link target id list",
        };
        if item_size < 2 {
            return Err(damaged);
        }
        let item = slice_at(list, offset + 2, item_size - 2).ok_or(damaged)?;
        items.push(Item { offset, data: item });
        offset += item_size;
    }
    Ok((items, at + 2 + size))
}

pub(crate) fn segments<'a>(items: &[Item<'a>]) -> Vec<Segment<'a>> {
    items
        .iter()
        .map(|item| Segment {
            offset: item.offset,
            entry: classify(item.data),
        })
        .collect()
}

fn classify(data: &[u8]) -> Entry<'_> {
    let Some(kind) = data.first().copied() else {
        return Entry::Other;
    };
    match kind & ITEM_CLASS_MASK {
        CLASS_ROOT => Entry::Root,
        CLASS_VOLUME => {
            c_string(data, VOLUME_NAME).map_or(Entry::Other, |name| Entry::Drive(Text::Ansi(name)))
        }
        CLASS_FILE_ENTRY => file_entry_name(data, kind).map_or(Entry::Other, Entry::Name),
        _ => Entry::Other,
    }
}

fn file_entry_name(data: &[u8], kind: u8) -> Option<Text<'_>> {
    if let Some(long) = long_name(data) {
        return Some(Text::Wide(long));
    }
    match kind & UNICODE_NAME {
        0 => c_string(data, FILE_ENTRY_NAME).map(Text::Ansi),
        _ => wide_string(data, FILE_ENTRY_NAME).map(Text::Wide),
    }
}

fn long_name(data: &[u8]) -> Option<String> {
    let signature = data
        .windows(EXTENSION_SIGNATURE.len())
        .position(|window| window == EXTENSION_SIGNATURE)?;
    let start = signature.checked_sub(EXTENSION_HEADER)?;
    let size = usize::from(u16_at(data, start)?);
    let block = data.get(start..)?.get(..size.min(data.len() - start))?;
    let offset = usize::from(u16_at(block, EXTENSION_LONG_NAME_OFFSET)?);
    if offset < EXTENSION_MIN_NAME {
        return None;
    }
    wide_string(block, offset).filter(|name| !name.is_empty())
}
