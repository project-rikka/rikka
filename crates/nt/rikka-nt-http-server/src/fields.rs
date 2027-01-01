use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::{User, Width, copy_in};

pub(crate) fn pointer_len(width: Width) -> u64 {
    match width {
        Width::Narrow => 4,
        Width::Wide => 8,
    }
}

#[derive(Debug)]
pub(crate) struct Writer {
    width: Width,
    pub(crate) bytes: Vec<u8>,
}

impl Writer {
    pub(crate) fn new(width: Width) -> Self {
        Self {
            width,
            bytes: Vec::new(),
        }
    }

    pub(crate) fn align(&mut self, step: u64) {
        let len = self.bytes.len().next_multiple_of(step as usize);
        self.bytes.resize(len, 0);
    }

    pub(crate) fn align_to_pointer(&mut self) {
        self.align(pointer_len(self.width));
    }

    pub(crate) fn half(&mut self, value: u16) {
        self.align(2);
        self.bytes.extend(value.to_le_bytes());
    }

    pub(crate) fn word(&mut self, value: u32) {
        self.align(4);
        self.bytes.extend(value.to_le_bytes());
    }

    pub(crate) fn long(&mut self, value: u64) {
        self.align(8);
        self.bytes.extend(value.to_le_bytes());
    }

    pub(crate) fn pointer(&mut self, address: u64) {
        self.align_to_pointer();
        self.width.append(&mut self.bytes, address);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader {
    width: Width,
    at: u64,
}

impl Reader {
    pub(crate) fn new(width: Width, at: u64) -> Self {
        Self { width, at }
    }

    pub(crate) fn align(&mut self, step: u64) {
        self.at = self.at.next_multiple_of(step);
    }

    pub(crate) fn align_to_pointer(&mut self) {
        self.align(pointer_len(self.width));
    }

    pub(crate) fn half(&mut self) -> Result<u16, NtStatus> {
        self.align(2);
        let value = User::new(self.at).read()?;
        self.at += 2;
        Ok(value)
    }

    pub(crate) fn word(&mut self) -> Result<u32, NtStatus> {
        self.align(4);
        let value = User::new(self.at).read()?;
        self.at += 4;
        Ok(value)
    }

    pub(crate) fn long(&mut self) -> Result<u64, NtStatus> {
        self.align(8);
        let value = User::new(self.at).read()?;
        self.at += 8;
        Ok(value)
    }

    pub(crate) fn pointer(&mut self) -> Result<u64, NtStatus> {
        self.align_to_pointer();
        let value = self.width.read(self.at)?;
        self.at += pointer_len(self.width);
        Ok(value)
    }

    pub(crate) fn skip(&mut self, len: u64) {
        self.at += len;
    }
}

pub(crate) fn bytes_at(address: u64, len: usize) -> Result<Vec<u8>, NtStatus> {
    let mut bytes = vec![0; len];
    if len != 0 {
        copy_in(address, &mut bytes)?;
    }
    Ok(bytes)
}
