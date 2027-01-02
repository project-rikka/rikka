use core::ptr::NonNull;
use core::slice;

use rikka_nt_executive::Tag;

use crate::attributes::Attributes;
use crate::attributes::attribute;
use crate::exports::SystemCallNumber;
use crate::exports::invoke;
use crate::exports::zw;
use crate::memory;
use crate::status::{
    BUFFER_OVERFLOW, BUFFER_TOO_SMALL, INSUFFICIENT_RESOURCES, OBJECT_NAME_NOT_FOUND, SUCCESS,
};
use crate::text::Text;

const TAG: Tag = Tag(u32::from_le_bytes(*b"KeyV"));

pub(crate) mod access {
    pub(crate) const READS: u32 = 0x2_0019;
    pub(crate) const ALL: u32 = 0xf_003f;
}

pub(crate) mod kind {
    pub(crate) const TEXT: u32 = 1;
    pub(crate) const NUMBER: u32 = 4;
}

pub(crate) struct OpenKey(u64);

pub(crate) struct Value {
    block: NonNull<u8>,
    pub(crate) kind: u32,
    len: usize,
}

impl Drop for OpenKey {
    fn drop(&mut self) {
        invoke(zw!("ZwClose"), &[self.0]);
    }
}

impl Drop for Value {
    fn drop(&mut self) {
        unsafe { memory::give_back(self.block) };
    }
}

const HEAD_LEN: usize = 12;

impl Value {
    pub(crate) fn bytes(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.block.as_ptr().add(HEAD_LEN), self.len) }
    }

    pub(crate) fn letters(&self) -> &[u16] {
        unsafe {
            let first = self.block.as_ptr().add(HEAD_LEN).cast::<u16>();
            slice::from_raw_parts(first, self.len / 2)
        }
    }

    pub(crate) fn text(&self) -> &[u16] {
        let letters = self.letters();
        let end = letters.iter().position(|&letter| letter == 0);
        &letters[..end.unwrap_or(letters.len())]
    }
}

impl OpenKey {
    fn ask(service: SystemCallNumber, path: &Text, access: u32) -> Result<Self, u32> {
        let flags = attribute::IGNORES_CASE | attribute::IS_KERNEL_HANDLE;
        let named = Attributes::named(path.as_unicode(), flags);
        let mut handle = 0_u64;
        let place = (&raw mut handle) as u64;
        let given = [place, access.into(), named.address(), 0, 0, 0, 0];
        match invoke(service, &given) {
            SUCCESS => Ok(Self(handle)),
            status => Err(status),
        }
    }

    pub(crate) fn open(path: &Text, access: u32) -> Result<Self, u32> {
        Self::ask(zw!("ZwOpenKey"), path, access)
    }

    pub(crate) fn create(path: &Text, access: u32) -> Result<Self, u32> {
        let letters = path.letters();
        let ends = letters.iter().enumerate().skip(1);
        for (end, _) in ends.filter(|&(_, &letter)| crate::text::is_separator(letter)) {
            let above = Text::of(&letters[..end]).ok_or(INSUFFICIENT_RESOURCES)?;
            let opened = Self::open(&above, access::READS).map(drop);
            if opened == Err(OBJECT_NAME_NOT_FOUND) {
                Self::ask(zw!("ZwCreateKey"), &above, access::ALL)?;
            }
        }
        Self::ask(zw!("ZwCreateKey"), path, access)
    }

    pub(crate) fn read(&self, name: &str) -> Result<Value, u32> {
        let mut wanted = Text::new(name.len()).ok_or(INSUFFICIENT_RESOURCES)?;
        wanted.add_plain(name);
        self.ask_value(zw!("ZwQueryValueKey"), wanted.as_unicode() as u64)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = Value> {
        (0..).map_while(|index| self.ask_value(zw!("ZwEnumerateValueKey"), index).ok())
    }

    fn ask_value(&self, service: SystemCallNumber, which: u64) -> Result<Value, u32> {
        const PARTIAL_VALUE: u64 = 2;
        const FIRST_ROOM: usize = 256;
        let mut room = FIRST_ROOM;
        loop {
            let block = memory::take(room, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
            let mut needed = 0_u32;
            let given = [
                self.0,
                which,
                PARTIAL_VALUE,
                block.as_ptr() as u64,
                room as u64,
                (&raw mut needed) as u64,
            ];
            let status = invoke(service, &given);
            if status == SUCCESS {
                let head = block.cast::<[u32; 3]>();
                let [_, kind, len] = unsafe { head.read() };
                return Ok(Value {
                    block,
                    kind,
                    len: len as usize,
                });
            }
            unsafe { memory::give_back(block) };
            let is_short = matches!(status, BUFFER_OVERFLOW | BUFFER_TOO_SMALL);
            if !is_short || needed as usize <= room {
                return Err(status);
            }
            room = needed as usize;
        }
    }

    pub(crate) fn write(&self, name: &str, kind: u32, data: &[u8]) -> Result<(), u32> {
        let mut wanted = Text::new(name.len()).ok_or(INSUFFICIENT_RESOURCES)?;
        wanted.add_plain(name);
        let given = [
            self.0,
            wanted.as_unicode() as u64,
            0,
            kind.into(),
            data.as_ptr() as u64,
            data.len() as u64,
        ];
        match invoke(zw!("ZwSetValueKey"), &given) {
            SUCCESS => Ok(()),
            status => Err(status),
        }
    }

    pub(crate) fn write_text(&self, name: &str, letters: &[u16]) -> Result<(), u32> {
        let text = Text::of(letters).ok_or(INSUFFICIENT_RESOURCES)?;
        let len = (letters.len() + 1) * size_of::<u16>();
        let first = text.letters().as_ptr().cast::<u8>();
        let bytes = unsafe { slice::from_raw_parts(first, len) };
        self.write(name, kind::TEXT, bytes)
    }

    pub(crate) fn into_handle(self) -> u64 {
        let handle = self.0;
        core::mem::forget(self);
        handle
    }
}
