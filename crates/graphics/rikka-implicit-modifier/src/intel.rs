use std::os::fd::BorrowedFd;

use rustix::io::Errno;
use rustix::ioctl::{Opcode, Updater, ioctl, opcode};

use crate::drm::{COMMAND_BASE, GROUP, Handle, failed};
use crate::{Error, LINEAR, Unsupported, vendor_modifier};

const INTEL: u64 = 0x01;

#[repr(C)]
struct GetTiling {
    handle: u32,
    tiling_mode: u32,
    swizzle_mode: u32,
    phys_swizzle_mode: u32,
}

const GET_TILING: Opcode = opcode::read_write::<GetTiling>(GROUP, COMMAND_BASE + 0x22);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tiling {
    None,
    X,
    Y,
}

impl Tiling {
    pub(crate) fn modifier(self) -> u64 {
        match self {
            Self::None => LINEAR,
            Self::X => vendor_modifier(INTEL, 1),
            Self::Y => vendor_modifier(INTEL, 2),
        }
    }

    fn from_kernel(mode: u32) -> Result<Tiling, Unsupported> {
        match mode {
            0 => Ok(Self::None),
            1 => Ok(Self::X),
            2 => Ok(Self::Y),
            unknown => Err(Unsupported::Tiling(unknown)),
        }
    }
}

pub(crate) fn tiling(device: BorrowedFd<'_>, handle: &Handle<'_>) -> Result<Tiling, Error> {
    let mut request = GetTiling {
        handle: handle.id(),
        tiling_mode: 0,
        swizzle_mode: 0,
        phys_swizzle_mode: 0,
    };
    match unsafe { ioctl(device, Updater::<GET_TILING, GetTiling>::new(&mut request)) } {
        Ok(()) => Ok(Tiling::from_kernel(request.tiling_mode)?),
        Err(Errno::OPNOTSUPP) => Ok(Tiling::None),
        Err(errno) => Err(failed("read the buffer tiling")(errno)),
    }
}
