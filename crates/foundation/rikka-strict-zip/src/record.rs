use crate::error::{Error, Result};

pub(crate) const LOCAL_SIGNATURE: [u8; 4] = *b"PK\x03\x04";
pub(crate) const CENTRAL_SIGNATURE: [u8; 4] = *b"PK\x01\x02";
pub(crate) const END_SIGNATURE: [u8; 4] = *b"PK\x05\x06";
pub(crate) const LOCAL_BYTES: usize = 30;
pub(crate) const CENTRAL_BYTES: usize = 46;
pub(crate) const END_BYTES: usize = 22;

const VERSION: u16 = 20;
const DATE: u16 = 0x0021;

/// How the bytes of an entry are kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Method {
    Stored,
    Deflated,
}

impl Method {
    fn code(self) -> u16 {
        match self {
            Self::Stored => 0,
            Self::Deflated => 8,
        }
    }

    fn from_code(code: u16) -> Option<Method> {
        match code {
            0 => Some(Self::Stored),
            8 => Some(Self::Deflated),
            _ => None,
        }
    }
}

/// One file inside an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub(crate) name: Box<str>,
    pub(crate) method: Method,
    pub(crate) crc32: u32,
    pub(crate) packed_len: u32,
    pub(crate) len: u32,
    pub(crate) offset: u32,
}

impl Entry {
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub fn method(&self) -> Method {
        self.method
    }

    /// The number of bytes the entry unpacks to.
    #[must_use]
    pub fn len(&self) -> u64 {
        u64::from(self.len)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub(crate) fn data_offset(&self) -> u64 {
        u64::from(self.offset) + (LOCAL_BYTES + self.name.len()) as u64
    }

    pub(crate) fn end(&self) -> u64 {
        self.data_offset() + u64::from(self.packed_len)
    }

    fn shared(&self, out: &mut Vec<u8>) {
        for field in [VERSION, 0, self.method.code(), 0, DATE] {
            out.extend(field.to_le_bytes());
        }
        for field in [self.crc32, self.packed_len, self.len] {
            out.extend(field.to_le_bytes());
        }
        out.extend((self.name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
    }

    pub(crate) fn local(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(LOCAL_BYTES + self.name.len());
        out.extend(LOCAL_SIGNATURE);
        self.shared(&mut out);
        out.extend(self.name.as_bytes());
        out
    }

    pub(crate) fn central(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(CENTRAL_BYTES + self.name.len());
        out.extend(CENTRAL_SIGNATURE);
        out.extend(VERSION.to_le_bytes());
        self.shared(&mut out);
        out.extend([0; 10]);
        out.extend(self.offset.to_le_bytes());
        out.extend(self.name.as_bytes());
        out
    }

    pub(crate) fn from_central(bytes: &[u8]) -> Result<(Entry, usize)> {
        let malformed = Error::Directory("record is cut short");
        let header = bytes.get(..CENTRAL_BYTES).ok_or(malformed)?;
        if header[..4] != CENTRAL_SIGNATURE {
            return Err(Error::Directory("record has no signature"));
        }
        let name_len = usize::from(u16_at(header, 28));
        let length = CENTRAL_BYTES + name_len;
        let name = bytes
            .get(CENTRAL_BYTES..length)
            .ok_or(Error::Directory("record is cut short"))?;
        let entry = Entry::from_shared(&header[6..], name, u32_at(header, 42))?;
        match entry.central() == bytes[..length] {
            true => Ok((entry, length)),
            false => Err(Error::entry(
                &entry.name,
                "directory record uses a refused feature",
            )),
        }
    }

    pub(crate) fn from_shared(shared: &[u8], name: &[u8], offset: u32) -> Result<Entry> {
        let name = std::str::from_utf8(name).map_err(|_| Error::Directory("name is not ASCII"))?;
        crate::name::check(name)?;
        Ok(Entry {
            name: name.into(),
            method: Method::from_code(u16_at(shared, 4))
                .ok_or_else(|| Error::entry(name, "unknown compression method"))?,
            crc32: u32_at(shared, 10),
            packed_len: u32_at(shared, 14),
            len: u32_at(shared, 18),
            offset,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct End {
    pub(crate) entries: u16,
    pub(crate) directory_len: u32,
    pub(crate) directory_offset: u32,
}

impl End {
    pub(crate) fn encode(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(END_BYTES);
        out.extend(END_SIGNATURE);
        out.extend([0; 4]);
        out.extend(self.entries.to_le_bytes());
        out.extend(self.entries.to_le_bytes());
        out.extend(self.directory_len.to_le_bytes());
        out.extend(self.directory_offset.to_le_bytes());
        out.extend([0; 2]);
        out
    }

    pub(crate) fn decode(bytes: &[u8; END_BYTES]) -> Option<End> {
        let end = End {
            entries: u16_at(bytes, 8),
            directory_len: u32_at(bytes, 12),
            directory_offset: u32_at(bytes, 16),
        };
        (end.encode() == bytes).then_some(end)
    }
}

pub(crate) fn u16_at(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

pub(crate) fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}
