use std::io;
use std::os::fd::OwnedFd;

use prost::Message;

use crate::memory;

pub const MAX_BODY: usize = 64 * 1024;
pub const MAX_DESCRIPTORS: usize = 16;

const INLINE: u8 = 0;
const IN_MEMORY: u8 = 1;

#[derive(Debug, thiserror::Error)]
pub enum PacketError {
    #[error("empty packet")]
    Empty,
    #[error("unknown packet form {0}")]
    UnknownForm(u8),
    #[error("packet lacks its memory file")]
    MissingMemory,
    #[error("failed to read the packet's memory file: {0}")]
    Memory(#[from] io::Error),
    #[error("malformed message: {0}")]
    Malformed(#[from] prost::DecodeError),
}

#[derive(Debug)]
pub struct Packet<M> {
    pub message: M,
    pub descriptors: Vec<Option<OwnedFd>>,
}

impl<M> Packet<M> {
    pub fn new(message: M) -> Packet<M> {
        Packet {
            message,
            descriptors: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_descriptors(mut self, descriptors: impl IntoIterator<Item = OwnedFd>) -> Packet<M> {
        self.descriptors.extend(descriptors.into_iter().map(Some));
        self
    }

    pub fn take(&mut self, index: u32) -> Option<OwnedFd> {
        self.descriptors.get_mut(index as usize)?.take()
    }
}

impl<M: Message + Default> Packet<M> {
    pub fn decode(bytes: &[u8], mut descriptors: Vec<OwnedFd>) -> Result<Packet<M>, PacketError> {
        let (form, body) = bytes.split_first().ok_or(PacketError::Empty)?;
        let message = match *form {
            INLINE => M::decode(body)?,
            IN_MEMORY => {
                let file = descriptors.pop().ok_or(PacketError::MissingMemory)?;
                M::decode(&memory::read(file)?[..])?
            }
            form => return Err(PacketError::UnknownForm(form)),
        };
        Ok(Packet::new(message).with_descriptors(descriptors))
    }

    pub(crate) fn encode(self) -> io::Result<Encoded> {
        let mut descriptors: Vec<OwnedFd> = self.descriptors.into_iter().flatten().collect();
        let mut bytes = Vec::with_capacity(self.message.encoded_len() + 1);
        bytes.push(INLINE);
        self.message.encode(&mut bytes).map_err(io::Error::other)?;
        if bytes.len() > MAX_BODY {
            descriptors.push(memory::write(&bytes[1..])?);
            bytes.clear();
            bytes.push(IN_MEMORY);
        }
        if descriptors.len() > MAX_DESCRIPTORS {
            return Err(io::Error::from(io::ErrorKind::ArgumentListTooLong));
        }
        Ok(Encoded { bytes, descriptors })
    }
}

#[derive(Debug)]
pub(crate) struct Encoded {
    pub(crate) bytes: Vec<u8>,
    pub(crate) descriptors: Vec<OwnedFd>,
}
