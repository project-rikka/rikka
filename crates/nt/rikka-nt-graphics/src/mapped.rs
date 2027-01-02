use std::io;
use std::os::fd::OwnedFd;

use rikka_vulkan::vk;

use crate::gpu::{Buffer, Device};
use crate::shared::Backing;

/// Memory the program reads and writes while the processor uses it, at an
/// address the program reaches, for other graphics libraries of the host.
#[derive(Debug)]
pub struct MappedMemory {
    buffer: Option<Buffer>,
    backing: Backing,
    address: u64,
}

impl MappedMemory {
    #[must_use]
    pub fn new(len: u64) -> Option<Self> {
        let usage = vk::BufferUsageFlags2::TRANSFER_SRC | vk::BufferUsageFlags2::TRANSFER_DST;
        let (buffer, backing) = Buffer::exported(Device::current()?, len, usage, true)
            .inspect_err(|error| tracing::warn!(len, "no memory to map: {error}"))
            .ok()?;
        Some(Self {
            address: buffer.mapped?,
            buffer: Some(buffer),
            backing,
        })
    }

    #[must_use]
    pub fn address(&self) -> u64 {
        self.address
    }

    /// How much was allocated, which is no less than was asked for.
    #[must_use]
    pub fn allocated(&self) -> u64 {
        self.backing.len
    }

    /// An opaque file of the memory for another library to keep.
    ///
    /// # Errors
    ///
    /// Fails when there are too many files.
    pub fn file(&self) -> io::Result<OwnedFd> {
        self.backing.file()
    }
}

impl Drop for MappedMemory {
    fn drop(&mut self) {
        if let (Some(buffer), Some(device)) = (self.buffer.take(), Device::current()) {
            buffer.destroy(device);
        }
    }
}
