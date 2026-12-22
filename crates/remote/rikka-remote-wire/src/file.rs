use crate::bytes::{Reader, Writer};
use crate::error::DecodeError;

#[derive(Clone, Debug, PartialEq)]
pub enum Parsed<T> {
    Complete { value: T, consumed: usize },
    Incomplete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHeader {
    pub id: u32,
    pub name: String,
    pub size: u64,
}

impl FileHeader {
    pub fn encode(&self, out: &mut Vec<u8>) {
        Writer(out).u32(self.id).str(&self.name).u64(self.size);
    }

    pub fn parse(bytes: &[u8]) -> Result<Parsed<FileHeader>, DecodeError> {
        let mut reader = Reader::new(0, bytes);
        match FileHeader::read(&mut reader) {
            Ok(value) => Ok(Parsed::Complete {
                value,
                consumed: reader.consumed_from(bytes),
            }),
            Err(DecodeError::Truncated(_)) => Ok(Parsed::Incomplete),
            Err(error) => Err(error),
        }
    }

    fn read(reader: &mut Reader<'_>) -> Result<FileHeader, DecodeError> {
        Ok(FileHeader {
            id: reader.u32()?,
            name: reader.str()?.to_owned(),
            size: reader.u64()?,
        })
    }
}
