use rikka_file_format::{Codec, DecodeError, Reader, Writer};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

const BLOCK: usize = 16 * 1024;
const LENGTH: usize = 4;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Metadata {
    pub size: u64,
    pub modified: Option<i64>,
    pub thumbnail: Option<Thumbnail>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbnail {
    pub width: u32,
    pub height: u32,
    pub picture: Vec<u8>,
}

impl Metadata {
    pub(crate) fn padded(&self, tag: usize) -> Zeroizing<Vec<u8>> {
        let mut content = Zeroizing::new(Vec::new());
        Writer::new(&mut content).put(self);
        let total = (LENGTH + content.len() + tag).next_multiple_of(BLOCK) - tag;
        let mut padded = Zeroizing::new(Vec::with_capacity(total));
        let length = u32::try_from(content.len()).expect("metadata fits in u32");
        padded.extend_from_slice(&length.to_le_bytes());
        padded.extend_from_slice(&content);
        padded.resize(total, 0);
        padded
    }

    pub(crate) fn unpadded(padded: &[u8]) -> Result<Metadata> {
        let (length, rest) = padded
            .split_first_chunk::<LENGTH>()
            .ok_or(Error::Malformed("metadata length"))?;
        let length = usize::try_from(u32::from_le_bytes(*length))
            .map_err(|_| Error::Malformed("metadata length"))?;
        let (content, padding) = rest
            .split_at_checked(length)
            .ok_or(Error::Malformed("metadata length"))?;
        if padding.iter().any(|byte| *byte != 0) {
            return Err(Error::Malformed("metadata padding"));
        }
        let mut reader = Reader::new(content);
        let metadata = reader.get::<Metadata>()?;
        reader.finish()?;
        Ok(metadata)
    }
}

impl Codec for Metadata {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.size);
        out.put(&self.modified);
        out.put(&self.thumbnail);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Metadata, DecodeError> {
        Ok(Metadata {
            size: input.get()?,
            modified: input.get()?,
            thumbnail: input.get()?,
        })
    }
}

impl Codec for Thumbnail {
    type Error = DecodeError;

    fn encode(&self, out: &mut Writer<'_>) {
        out.put(&self.width);
        out.put(&self.height);
        out.bytes(&self.picture);
    }

    fn decode(input: &mut Reader<'_>) -> Result<Thumbnail, DecodeError> {
        Ok(Thumbnail {
            width: input.get()?,
            height: input.get()?,
            picture: input.bytes()?.to_vec(),
        })
    }
}
