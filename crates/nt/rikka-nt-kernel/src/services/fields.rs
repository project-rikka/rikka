use rikka_nt_abi::NtStatus;

use super::arguments::{DONE, Reply};
use crate::cpu::User;

#[derive(Debug, Default)]
pub(crate) struct Fields(Vec<u8>);

impl Fields {
    fn put<const N: usize>(mut self, bytes: [u8; N]) -> Self {
        self.0.resize(self.0.len().next_multiple_of(N), 0);
        self.0.extend(bytes);
        self
    }

    pub(crate) fn byte(self, value: u8) -> Self {
        self.put([value])
    }

    pub(crate) fn short(self, value: u16) -> Self {
        self.put(value.to_le_bytes())
    }

    pub(crate) fn half(self, value: u32) -> Self {
        self.put(value.to_le_bytes())
    }

    pub(crate) fn word(self, value: u64) -> Self {
        self.put(value.to_le_bytes())
    }

    pub(crate) fn bytes(mut self, bytes: &[u8]) -> Self {
        self.0.extend(bytes);
        self
    }

    pub(crate) fn until(mut self, offset: usize) -> Self {
        self.0.resize(self.0.len().max(offset), 0);
        self
    }

    pub(crate) fn reply(self, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
        let needed = self.0.len() as u32;
        let written = self.write(to, len as usize);
        if let Some(returned) = returned.given() {
            returned.write(needed)?;
        }
        written
    }

    pub(crate) fn reply_to_buffer(self, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
        match self.reply(to, len, returned) {
            Err(NtStatus::INFO_LENGTH_MISMATCH) => Err(NtStatus::BUFFER_TOO_SMALL),
            reply => reply,
        }
    }

    pub(crate) fn reply_exactly(self, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
        if self.0.len() != len as usize {
            return Err(NtStatus::INFO_LENGTH_MISMATCH);
        }
        self.reply(to, len, returned)
    }

    pub(crate) fn reply_wide(self, to: User<u8>, len: u64, returned: User<u64>) -> Reply {
        let needed = self.0.len() as u64;
        let written = self.write(to, len as usize);
        if let Some(returned) = returned.given() {
            returned.write(needed)?;
        }
        written
    }

    pub(crate) fn reply_partly(
        self,
        to: User<u8>,
        len: u32,
    ) -> Result<(NtStatus, usize), NtStatus> {
        let written = self.0.len().min(len as usize);
        to.write_all(&self.0[..written])?;
        let status = if written < self.0.len() {
            NtStatus::BUFFER_OVERFLOW
        } else {
            NtStatus::SUCCESS
        };
        Ok((status, written))
    }

    pub(crate) fn reply_as_far(self, to: User<u8>, len: u32, returned: User<u32>) -> Reply {
        let needed = self.0.len() as u32;
        let (status, _) = self.reply_partly(to, len)?;
        if let Some(returned) = returned.given() {
            returned.write(needed)?;
        }
        if status == NtStatus::SUCCESS {
            DONE
        } else {
            Err(status)
        }
    }

    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.0
    }

    fn write(self, to: User<u8>, len: usize) -> Reply {
        if len < self.0.len() {
            return Err(NtStatus::INFO_LENGTH_MISMATCH);
        }
        to.write_all(&self.0)?;
        DONE
    }
}
