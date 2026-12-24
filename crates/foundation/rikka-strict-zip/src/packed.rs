use std::borrow::Cow;

use rikka_deflate::{Deflater, Inflater, crc32};

use crate::error::{Error, Result};
use crate::record::{Entry, Method};

/// The bytes of one entry, ready to be written.
#[derive(Clone, Debug)]
pub struct Packed<'a> {
    pub(crate) method: Method,
    pub(crate) crc32: u32,
    pub(crate) len: usize,
    pub(crate) data: Cow<'a, [u8]>,
}

impl<'a> Packed<'a> {
    #[must_use]
    pub fn stored(bytes: &'a [u8]) -> Packed<'a> {
        Packed {
            method: Method::Stored,
            crc32: crc32(bytes),
            len: bytes.len(),
            data: Cow::Borrowed(bytes),
        }
    }

    #[must_use]
    pub fn deflated(bytes: &[u8], deflater: &mut Deflater) -> Packed<'a> {
        let mut data = Vec::new();
        deflater.deflate(bytes, &mut data);
        Packed {
            method: Method::Deflated,
            crc32: crc32(bytes),
            len: bytes.len(),
            data: Cow::Owned(data),
        }
    }
}

pub(crate) fn unpack(entry: &Entry, packed: Vec<u8>) -> Result<Vec<u8>> {
    let malformed = |reason| Error::entry(&entry.name, reason);
    let bytes = match entry.method {
        Method::Stored => packed,
        Method::Deflated => {
            let len = entry.len as usize;
            let mut bytes = Vec::new();
            let consumed = Inflater::new()
                .inflate(&packed, &mut bytes, len)
                .map_err(|_| malformed("compressed data is damaged"))?;
            if consumed != packed.len() {
                return Err(malformed("compressed data ends early"));
            }
            bytes
        }
    };
    if bytes.len() as u64 != entry.len() {
        return Err(malformed("length differs from its header"));
    }
    match crc32(&bytes) == entry.crc32 {
        true => Ok(bytes),
        false => Err(malformed("checksum differs from its header")),
    }
}
