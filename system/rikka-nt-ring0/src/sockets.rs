mod buffer;
mod endpoint;
mod line;
mod provider;
mod socket;
mod tables;

use core::ptr;

pub(crate) use provider::{attach, detach, offer};

type Events = *const u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Basic,
    Listener,
    Connection,
}

mod event {
    use crate::status::INVALID_PARAMETER;

    pub(super) const RECEIVE: u32 = 0x40;
    pub(super) const DISCONNECT: u32 = 0x80;
    pub(super) const ACCEPT: u32 = 0x200;
    pub(super) const IS_OFF: u32 = 0x8000_0000;

    pub(super) const ACCEPT_AT: usize = 0;
    pub(super) const RECEIVE_AT: usize = 0;
    pub(super) const DISCONNECT_AT: usize = 1;

    #[repr(C)]
    struct Wanted {
        interface: *const u8,
        mask: u32,
    }

    pub(super) unsafe fn mask_of([place, len]: [u64; 2]) -> Result<u32, u32> {
        if place == 0 || len < size_of::<Wanted>() as u64 {
            return Err(INVALID_PARAMETER);
        }
        Ok(unsafe { (*(place as *const Wanted)).mask })
    }
}

#[derive(Clone, Copy)]
#[repr(C, align(4))]
struct AddressOf {
    bytes: [u8; AddressOf::ROOM],
}

impl AddressOf {
    const ROOM: usize = 28;
    const INTERNET_6: u16 = 23;

    fn len_for(family: u16) -> usize {
        const PLAIN_LEN: usize = 16;
        match family {
            Self::INTERNET_6 => Self::ROOM,
            _ => PLAIN_LEN,
        }
    }

    fn len(&self) -> usize {
        Self::len_for(u16::from_le_bytes([self.bytes[0], self.bytes[1]]))
    }

    unsafe fn read(from: *const u8) -> Option<Self> {
        if from.is_null() {
            return None;
        }
        let mut address = Self {
            bytes: [0; Self::ROOM],
        };
        unsafe {
            let family = from.cast::<u16>().read_unaligned();
            let to = address.bytes.as_mut_ptr();
            ptr::copy_nonoverlapping(from, to, Self::len_for(family));
        }
        Some(address)
    }

    unsafe fn write(&self, to: *mut u8) -> u64 {
        let len = self.len();
        if !to.is_null() {
            unsafe { ptr::copy_nonoverlapping(self.bytes.as_ptr(), to, len) };
        }
        len as u64
    }
}
