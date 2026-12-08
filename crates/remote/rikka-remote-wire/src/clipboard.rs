use crate::bytes::{Reader, Writer};
use crate::error::DecodeError;

const INLINE: u8 = 0;
const DEFERRED: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardContent {
    Inline(Vec<u8>),
    Deferred,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipboardEntry {
    pub mime: String,
    pub content: ClipboardContent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardMessage {
    Offer {
        serial: u32,
        entries: Vec<ClipboardEntry>,
    },
    Request {
        serial: u32,
        request: u32,
        mime: String,
    },
    Unavailable {
        request: u32,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct ClipboardTypes {
    pub(crate) offer: u8,
    pub(crate) request: u8,
    pub(crate) unavailable: u8,
}

impl ClipboardTypes {
    pub(crate) fn contains(self, kind: u8) -> bool {
        kind == self.offer || kind == self.request || kind == self.unavailable
    }
}

impl ClipboardMessage {
    pub(crate) fn kind(&self, types: ClipboardTypes) -> u8 {
        match self {
            ClipboardMessage::Offer { .. } => types.offer,
            ClipboardMessage::Request { .. } => types.request,
            ClipboardMessage::Unavailable { .. } => types.unavailable,
        }
    }

    pub(crate) fn write(&self, writer: &mut Writer<'_>) {
        match self {
            ClipboardMessage::Offer { serial, entries } => {
                let listed = &entries[..entries.len().min(usize::from(u8::MAX))];
                writer.u32(*serial).u8(listed.len() as u8);
                for entry in listed {
                    writer.str(&entry.mime);
                    match &entry.content {
                        ClipboardContent::Inline(data) => {
                            writer.u8(INLINE).bytes(data);
                        }
                        ClipboardContent::Deferred => {
                            writer.u8(DEFERRED);
                        }
                    }
                }
            }
            ClipboardMessage::Request {
                serial,
                request,
                mime,
            } => {
                writer.u32(*serial).u32(*request).str(mime);
            }
            ClipboardMessage::Unavailable { request } => {
                writer.u32(*request);
            }
        }
    }

    pub(crate) fn read(
        kind: u8,
        types: ClipboardTypes,
        reader: &mut Reader<'_>,
    ) -> Result<ClipboardMessage, DecodeError> {
        if kind == types.offer {
            let serial = reader.u32()?;
            let count = reader.u8()?;
            let entries = (0..count)
                .map(|_| read_entry(reader))
                .collect::<Result<Vec<_>, _>>()?;
            return Ok(ClipboardMessage::Offer { serial, entries });
        }
        if kind == types.request {
            return Ok(ClipboardMessage::Request {
                serial: reader.u32()?,
                request: reader.u32()?,
                mime: reader.str()?.to_owned(),
            });
        }
        Ok(ClipboardMessage::Unavailable {
            request: reader.u32()?,
        })
    }
}

fn read_entry(reader: &mut Reader<'_>) -> Result<ClipboardEntry, DecodeError> {
    let mime = reader.str()?.to_owned();
    let content = match reader.u8()? {
        INLINE => ClipboardContent::Inline(reader.bytes()?.to_vec()),
        DEFERRED => ClipboardContent::Deferred,
        other => {
            return Err(DecodeError::InvalidValue {
                field: "clipboard content",
                value: u64::from(other),
            });
        }
    };
    Ok(ClipboardEntry { mime, content })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipboardHeader {
    pub request: u32,
    pub size: u64,
}

impl ClipboardHeader {
    pub const BYTES: usize = 12;

    pub fn encode(&self, out: &mut Vec<u8>) {
        Writer(out).u32(self.request).u64(self.size);
    }

    #[must_use]
    pub fn decode(bytes: [u8; ClipboardHeader::BYTES]) -> ClipboardHeader {
        let [a, b, c, d, size @ ..] = bytes;
        ClipboardHeader {
            request: u32::from_le_bytes([a, b, c, d]),
            size: u64::from_le_bytes(size),
        }
    }
}
