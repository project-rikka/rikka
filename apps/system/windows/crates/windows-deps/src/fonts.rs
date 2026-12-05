const COLLECTION: &[u8; 4] = b"ttcf";

const NAME: &[u8; 4] = b"name";

const GLYF: &[u8; 4] = b"glyf";

const FULL_NAME: u16 = 4;

const FAMILY_NAME: u16 = 1;

const WINDOWS_PLATFORM: u16 = 3;

const MACINTOSH_PLATFORM: u16 = 1;

const ENGLISH_US: u16 = 0x0409;

const TABLE_RECORD: usize = 16;

const NAME_RECORD: usize = 12;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Face {
    pub(crate) name: String,
    pub(crate) outlines: Outlines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outlines {
    TrueType,
    OpenType,
}

impl Face {
    pub(crate) fn registry_name(&self) -> String {
        let kind = match self.outlines {
            Outlines::TrueType => "TrueType",
            Outlines::OpenType => "OpenType",
        };
        format!("{} ({kind})", self.name)
    }
}

pub(crate) fn faces(font: &[u8]) -> Option<Vec<Face>> {
    if font.get(..4)? == COLLECTION {
        let count = u32_at(font, 8)? as usize;
        (0..count)
            .map(|index| face(font, u32_at(font, 12 + index * 4)? as usize))
            .collect()
    } else {
        Some(vec![face(font, 0)?])
    }
}

fn face(font: &[u8], offset: usize) -> Option<Face> {
    let tables = u16_at(font, offset + 4)? as usize;
    let mut name = None;
    let mut outlines = Outlines::OpenType;
    for index in 0..tables {
        let record = offset + 12 + index * TABLE_RECORD;
        let tag = font.get(record..record + 4)?;
        if tag == NAME {
            let start = u32_at(font, record + 8)? as usize;
            let length = u32_at(font, record + 12)? as usize;
            name = Some(font.get(start..start.checked_add(length)?)?);
        } else if tag == GLYF {
            outlines = Outlines::TrueType;
        }
    }
    let table = name?;
    let name = best_name(table, FULL_NAME).or_else(|| best_name(table, FAMILY_NAME))?;
    Some(Face { name, outlines })
}

fn best_name(table: &[u8], wanted: u16) -> Option<String> {
    let count = u16_at(table, 2)? as usize;
    let storage = u16_at(table, 4)? as usize;
    let mut best: Option<(u8, String)> = None;
    for index in 0..count {
        let record = 6 + index * NAME_RECORD;
        let platform = u16_at(table, record)?;
        let language = u16_at(table, record + 4)?;
        if u16_at(table, record + 6)? != wanted {
            continue;
        }
        let length = u16_at(table, record + 8)? as usize;
        let start = storage + u16_at(table, record + 10)? as usize;
        let Some(bytes) = table.get(start..start + length) else {
            continue;
        };
        let (rank, text) = match platform {
            WINDOWS_PLATFORM => (if language == ENGLISH_US { 0 } else { 1 }, utf16_be(bytes)),
            MACINTOSH_PLATFORM if language == 0 => (2, ascii(bytes)),
            _ => continue,
        };
        let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
            continue;
        };
        if best.as_ref().is_none_or(|(found, _)| rank < *found) {
            best = Some((rank, text.trim().to_owned()));
        }
    }
    best.map(|(_, text)| text)
}

fn utf16_be(bytes: &[u8]) -> Option<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    String::from_utf16(
        &pairs
            .iter()
            .map(|&pair| u16::from_be_bytes(pair))
            .collect::<Vec<_>>(),
    )
    .ok()
}

fn ascii(bytes: &[u8]) -> Option<String> {
    bytes
        .is_ascii()
        .then(|| String::from_utf8_lossy(bytes).into_owned())
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}
