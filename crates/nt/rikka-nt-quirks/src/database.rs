const SIGNATURE: &[u8] = b"sdbf";
const SIGNATURE_AT: usize = 8;
const HEADER_LEN: usize = 12;

const DATABASE: u16 = 0x7001;
const LIBRARY: u16 = 0x7002;
const QUIRK: u16 = 0x702b;
const STRINGS: u16 = 0x7801;
const STRING: u16 = 0x8801;

const IS_GENERAL: u16 = 0x100a;
const IS_LEFT_OUT: u16 = 0x1018;
const COMPONENT: u16 = 0x3002;
const INDEX: u16 = 0x3003;
const EDITIONS: u16 = 0x4055;
const FIXED_IN: u16 = 0x501c;
const NAME: u16 = 0x6001;
const COMMAND: u16 = 0x6008;
const IDENTIFIER: u16 = 0x9010;

/// One thing Windows does differently for older programs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quirk {
    pub name: String,
    /// The part of Windows it belongs to.
    pub component: u16,
    /// Its place among those of its component.
    pub index: u16,
    pub identifier: [u8; 16],
    /// A bit for each edition of Windows that has it.
    pub editions: u32,
    /// Programs made for this version or a later one do without it.
    pub fixed_in: u64,
    pub command: String,
    pub is_general: bool,
}

#[derive(Clone, Copy, Debug)]
struct Tag<'a> {
    kind: u16,
    start: usize,
    data: &'a [u8],
}

impl<'a> Tag<'a> {
    fn number<const LEN: usize>(self) -> Option<[u8; LEN]> {
        self.data.try_into().ok()
    }

    fn children(self) -> Tags<'a> {
        Tags {
            bytes: self.data,
            start: self.start,
            at: 0,
        }
    }

    fn find(self, kind: u16) -> Option<Self> {
        self.children().find(|tag| tag.kind == kind)
    }
}

#[derive(Clone, Copy, Debug)]
struct Tags<'a> {
    bytes: &'a [u8],
    start: usize,
    at: usize,
}

impl Tags<'_> {
    fn bytes_at<const LEN: usize>(&self, at: usize) -> Option<[u8; LEN]> {
        self.bytes.get(at..)?.first_chunk().copied()
    }
}

impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;

    fn next(&mut self) -> Option<Tag<'a>> {
        let kind = u16::from_le_bytes(self.bytes_at(self.at)?);
        let data_at = self.at + size_of::<u16>();
        let (data_at, len) = match kind >> 12 {
            1 => (data_at, 0),
            2 => (data_at, 1),
            3 => (data_at, 2),
            4 | 6 => (data_at, 4),
            5 => (data_at, 8),
            7..=9 => {
                let len = u32::from_le_bytes(self.bytes_at(data_at)?);
                (data_at + size_of::<u32>(), len as usize)
            }
            _ => return None,
        };
        let end = data_at.checked_add(len)?;
        let data = self.bytes.get(data_at..end)?;
        self.at = end.next_multiple_of(2);
        Some(Tag {
            kind,
            start: self.start + data_at,
            data,
        })
    }
}

fn text(file: &[u8], strings: Tag<'_>, reference: Tag<'_>) -> Option<String> {
    const TAG_LEN: usize = size_of::<u16>() + size_of::<u32>();
    let at = u32::from_le_bytes(reference.number()?) as usize;
    let start = strings.start - TAG_LEN + at;
    let mut found = Tags {
        bytes: file.get(..strings.start + strings.data.len())?,
        start: 0,
        at: start,
    };
    let string = found.next().filter(|tag| tag.kind == STRING)?;
    let (pairs, _) = string.data.as_chunks();
    let units: Vec<_> = pairs
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16(&units).ok()
}

/// The quirks a compatibility database lists, or nothing when it is damaged.
#[must_use]
pub fn quirks(database: &[u8]) -> Option<Vec<Quirk>> {
    if !database.get(SIGNATURE_AT..)?.starts_with(SIGNATURE) {
        return None;
    }
    let file = Tag {
        kind: 0,
        start: HEADER_LEN,
        data: database.get(HEADER_LEN..)?,
    };
    let strings = file.find(STRINGS)?;
    let library = file.find(DATABASE)?.find(LIBRARY)?;
    let listed = library.children().filter(|tag| tag.kind == QUIRK);
    listed
        .filter(|tag| tag.find(IS_LEFT_OUT).is_none())
        .map(|tag| {
            let (mut quirk, mut component, mut index) = (Quirk::default(), None, None);
            for field in tag.children() {
                match field.kind {
                    IS_GENERAL => quirk.is_general = true,
                    COMPONENT => component = Some(u16::from_le_bytes(field.number()?)),
                    INDEX => index = Some(u16::from_le_bytes(field.number()?)),
                    EDITIONS => quirk.editions = u32::from_le_bytes(field.number()?),
                    FIXED_IN => quirk.fixed_in = u64::from_le_bytes(field.number()?),
                    NAME => quirk.name = text(database, strings, field)?,
                    COMMAND => quirk.command = text(database, strings, field)?,
                    IDENTIFIER => quirk.identifier = field.number()?,
                    _ => {}
                }
            }
            (quirk.component, quirk.index) = (component?, index?);
            Some(quirk)
        })
        .collect()
}
