use crate::error::{Error, Result};

const MAX_DEPTH: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Cbor {
    Unsigned(u64),
    Negative(u64),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<Cbor>),
    Map(Vec<(Cbor, Cbor)>),
    Bool(bool),
    Null,
}

impl Cbor {
    pub(crate) fn text(text: &str) -> Cbor {
        Cbor::Text(text.to_owned())
    }

    pub(crate) fn bytes(bytes: impl Into<Vec<u8>>) -> Cbor {
        Cbor::Bytes(bytes.into())
    }

    pub(crate) fn record(fields: impl IntoIterator<Item = (&'static str, Cbor)>) -> Cbor {
        Cbor::Map(
            fields
                .into_iter()
                .map(|(name, value)| (Cbor::text(name), value))
                .collect(),
        )
    }

    pub(crate) fn variant(name: &'static str, value: Cbor) -> Cbor {
        Cbor::record([(name, value)])
    }

    pub(crate) fn field(&self, name: &str) -> Option<&Cbor> {
        let Cbor::Map(pairs) = self else {
            return None;
        };
        pairs
            .iter()
            .find(|(key, _)| matches!(key, Cbor::Text(text) if text == name))
            .map(|(_, value)| value)
    }

    pub(crate) fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Cbor::Bytes(bytes) => Some(bytes),
            _ => None,
        }
    }

    pub(crate) fn as_unsigned(&self) -> Option<u64> {
        match self {
            Cbor::Unsigned(value) => Some(*value),
            _ => None,
        }
    }

    pub(crate) fn variant_name(&self) -> Option<&str> {
        match self {
            Cbor::Text(name) => Some(name),
            Cbor::Map(pairs) if pairs.len() == 1 => match &pairs[0].0 {
                Cbor::Text(name) => Some(name),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn variant_value(&self) -> Option<&Cbor> {
        match self {
            Cbor::Map(pairs) if pairs.len() == 1 => Some(&pairs[0].1),
            _ => None,
        }
    }

    pub(crate) fn array_of_bytes(&self, length: usize) -> Option<Vec<u8>> {
        match self {
            Cbor::Bytes(bytes) if bytes.len() == length => Some(bytes.clone()),
            Cbor::Array(items) if items.len() == length => items
                .iter()
                .map(|item| item.as_unsigned().and_then(|byte| u8::try_from(byte).ok()))
                .collect(),
            _ => None,
        }
    }
}

pub(crate) fn encode(value: &Cbor) -> Vec<u8> {
    let mut out = Vec::new();
    write(&mut out, value);
    out
}

fn head(out: &mut Vec<u8>, major: u8, value: u64) {
    let major = major << 5;
    match value {
        0..=23 => out.push(major | value as u8),
        24..=0xff => {
            out.push(major | 24);
            out.push(value as u8);
        }
        0x100..=0xffff => {
            out.push(major | 25);
            out.extend_from_slice(&(value as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(major | 26);
            out.extend_from_slice(&(value as u32).to_be_bytes());
        }
        _ => {
            out.push(major | 27);
            out.extend_from_slice(&value.to_be_bytes());
        }
    }
}

fn write(out: &mut Vec<u8>, value: &Cbor) {
    match value {
        Cbor::Unsigned(number) => head(out, 0, *number),
        Cbor::Negative(number) => head(out, 1, *number),
        Cbor::Bytes(bytes) => {
            head(out, 2, bytes.len() as u64);
            out.extend_from_slice(bytes);
        }
        Cbor::Text(text) => {
            head(out, 3, text.len() as u64);
            out.extend_from_slice(text.as_bytes());
        }
        Cbor::Array(items) => {
            head(out, 4, items.len() as u64);
            for item in items {
                write(out, item);
            }
        }
        Cbor::Map(pairs) => {
            head(out, 5, pairs.len() as u64);
            for (key, value) in pairs {
                write(out, key);
                write(out, value);
            }
        }
        Cbor::Bool(false) => out.push(0xf4),
        Cbor::Bool(true) => out.push(0xf5),
        Cbor::Null => out.push(0xf6),
    }
}

pub(crate) fn decode(bytes: &[u8]) -> Result<Cbor> {
    let mut reader = Reader { bytes, at: 0 };
    reader.value(0)
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8]> {
        let end = self
            .at
            .checked_add(count)
            .filter(|end| *end <= self.bytes.len())
            .ok_or(Error::Malformed("cbor ends early"))?;
        let slice = &self.bytes[self.at..end];
        self.at = end;
        Ok(slice)
    }

    fn argument(&mut self, info: u8) -> Result<u64> {
        Ok(match info {
            0..=23 => u64::from(info),
            24 => u64::from(self.take(1)?[0]),
            25 => u64::from(u16::from_be_bytes(
                self.take(2)?
                    .try_into()
                    .map_err(|_| Error::Malformed("cbor"))?,
            )),
            26 => u64::from(u32::from_be_bytes(
                self.take(4)?
                    .try_into()
                    .map_err(|_| Error::Malformed("cbor"))?,
            )),
            27 => u64::from_be_bytes(
                self.take(8)?
                    .try_into()
                    .map_err(|_| Error::Malformed("cbor"))?,
            ),
            _ => {
                return Err(Error::Malformed(
                    "indefinite cbor lengths are not supported",
                ));
            }
        })
    }

    fn length(&mut self, info: u8) -> Result<usize> {
        usize::try_from(self.argument(info)?).map_err(|_| Error::Malformed("cbor length"))
    }

    fn value(&mut self, depth: usize) -> Result<Cbor> {
        if depth > MAX_DEPTH {
            return Err(Error::Malformed("cbor nests too deeply"));
        }
        let initial = self.take(1)?[0];
        let (major, info) = (initial >> 5, initial & 0x1f);
        Ok(match major {
            0 => Cbor::Unsigned(self.argument(info)?),
            1 => Cbor::Negative(self.argument(info)?),
            2 => {
                let length = self.length(info)?;
                Cbor::Bytes(self.take(length)?.to_vec())
            }
            3 => {
                let length = self.length(info)?;
                Cbor::Text(
                    String::from_utf8(self.take(length)?.to_vec())
                        .map_err(|_| Error::Malformed("cbor text is not utf-8"))?,
                )
            }
            4 => {
                let count = self.length(info)?;
                let mut items = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    items.push(self.value(depth + 1)?);
                }
                Cbor::Array(items)
            }
            5 => {
                let count = self.length(info)?;
                let mut pairs = Vec::with_capacity(count.min(1024));
                for _ in 0..count {
                    pairs.push((self.value(depth + 1)?, self.value(depth + 1)?));
                }
                Cbor::Map(pairs)
            }
            6 => {
                self.argument(info)?;
                self.value(depth + 1)?
            }
            7 => match info {
                20 => Cbor::Bool(false),
                21 => Cbor::Bool(true),
                22 | 23 => Cbor::Null,
                25 => {
                    self.take(2)?;
                    Cbor::Null
                }
                26 => {
                    self.take(4)?;
                    Cbor::Null
                }
                27 => {
                    self.take(8)?;
                    Cbor::Null
                }
                _ => return Err(Error::Malformed("unsupported cbor simple value")),
            },
            _ => return Err(Error::Malformed("unknown cbor major type")),
        })
    }
}
