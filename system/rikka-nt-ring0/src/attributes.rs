use core::ptr;

use crate::driver::UnicodeString;
use crate::exports::Descriptor;

pub(crate) mod attribute {
    pub(crate) const IGNORES_CASE: u32 = 0x40;
    pub(crate) const OPENS_IF_THERE: u32 = 0x80;
    pub(crate) const IS_KERNEL_HANDLE: u32 = 0x200;
}

#[repr(C)]
pub(crate) struct Attributes {
    len: u32,
    pub(crate) root: u64,
    pub(crate) name: *const UnicodeString,
    pub(crate) flags: u32,
    pub(crate) security: *const Descriptor,
    quality: *const u32,
}

impl Attributes {
    pub(crate) const NONE: Self = Self::named(ptr::null(), 0);

    pub(crate) const fn named(name: *const UnicodeString, flags: u32) -> Self {
        Self {
            len: size_of::<Self>() as u32,
            root: 0,
            name,
            flags,
            security: ptr::null(),
            quality: ptr::null(),
        }
    }

    pub(crate) const fn below(self, root: u64) -> Self {
        Self { root, ..self }
    }

    pub(crate) const fn with_quality(self, quality: *const u32) -> Self {
        Self { quality, ..self }
    }

    pub(crate) fn address(&self) -> u64 {
        ptr::from_ref(self) as u64
    }
}
