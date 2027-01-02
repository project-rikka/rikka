use rikka_nt_abi::NtStatus;
use rikka_nt_abi::memory::{
    PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
    PAGE_NOACCESS, PAGE_NOCACHE, PAGE_READONLY, PAGE_READWRITE, PAGE_TREATMENT, PAGE_WRITECOMBINE,
    PAGE_WRITECOPY,
};
use rustix::mm::ProtFlags;

use super::space::Access;

/// A checked `PAGE_*` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protect(u32);

impl Protect {
    pub(crate) const NO_ACCESS: Self = Self(PAGE_NOACCESS);
    pub const READ_ONLY: Self = Self(PAGE_READONLY);
    pub const READ_WRITE: Self = Self(PAGE_READWRITE);
    pub(crate) const WRITE_COPY: Self = Self(PAGE_WRITECOPY);
    pub(crate) const EXECUTE_READ_WRITE: Self = Self(PAGE_EXECUTE_READWRITE);
    pub(crate) const EXECUTE_WRITE_COPY: Self = Self(PAGE_EXECUTE_WRITECOPY);

    pub(crate) fn new(value: u32) -> Result<Self, NtStatus> {
        let modifiers = PAGE_GUARD | PAGE_NOCACHE | PAGE_WRITECOMBINE | PAGE_TREATMENT;
        let access = value & !modifiers;
        let is_known = access.is_power_of_two() && access <= PAGE_EXECUTE_WRITECOPY;
        let is_bare = access != PAGE_NOACCESS || value & modifiers == 0;
        if is_known && is_bare {
            Ok(Self(value & !PAGE_TREATMENT))
        } else {
            Err(NtStatus::INVALID_PAGE_PROTECTION)
        }
    }

    pub(crate) fn for_section(protection: rikka_nt_image::Protection) -> Self {
        Self(
            match (protection.execute, protection.write, protection.read) {
                (true, true, _) => PAGE_EXECUTE_WRITECOPY,
                (true, false, true) => PAGE_EXECUTE_READ,
                (true, false, false) => PAGE_EXECUTE,
                (false, true, _) => PAGE_WRITECOPY,
                (false, false, true) => PAGE_READONLY,
                (false, false, false) => PAGE_NOACCESS,
            },
        )
    }

    pub(crate) fn bits(self) -> u32 {
        self.0
    }

    pub(crate) fn file_access(self) -> u32 {
        const READ_DATA: u32 = 0x1;
        const WRITE_DATA: u32 = 0x2;
        const EXECUTE: u32 = 0x20;
        match self.0 & 0xff {
            PAGE_READWRITE => READ_DATA | WRITE_DATA,
            PAGE_EXECUTE => EXECUTE,
            PAGE_EXECUTE_READ | PAGE_EXECUTE_WRITECOPY => EXECUTE | READ_DATA,
            PAGE_EXECUTE_READWRITE => EXECUTE | READ_DATA | WRITE_DATA,
            _ => READ_DATA,
        }
    }

    pub(crate) fn is_guard(self) -> bool {
        self.0 & PAGE_GUARD != 0
    }

    pub(crate) fn without_guard(self) -> Self {
        Self(self.0 & !PAGE_GUARD)
    }

    pub(crate) fn with_guard(self) -> Self {
        Self(self.0 | PAGE_GUARD)
    }

    pub(crate) fn is_copy_on_write(self) -> bool {
        self.0 & (PAGE_WRITECOPY | PAGE_EXECUTE_WRITECOPY) != 0
    }

    pub(crate) fn allows(self, access: Access) -> bool {
        self.host().contains(match access {
            Access::Read => ProtFlags::READ,
            Access::Write => ProtFlags::WRITE,
            Access::Execute => ProtFlags::EXEC,
        })
    }

    pub(crate) fn host(self) -> ProtFlags {
        if self.is_guard() {
            return ProtFlags::empty();
        }
        match self.0 & 0xff {
            PAGE_READONLY => ProtFlags::READ,
            PAGE_READWRITE | PAGE_WRITECOPY => ProtFlags::READ | ProtFlags::WRITE,
            PAGE_EXECUTE | PAGE_EXECUTE_READ => ProtFlags::READ | ProtFlags::EXEC,
            PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY => {
                ProtFlags::READ | ProtFlags::WRITE | ProtFlags::EXEC
            }
            _ => ProtFlags::empty(),
        }
    }

    pub(crate) fn host_where(self, runs_data: bool) -> ProtFlags {
        let rights = self.host();
        if runs_data && rights.contains(ProtFlags::READ) {
            rights | ProtFlags::EXEC
        } else {
            rights
        }
    }
}
