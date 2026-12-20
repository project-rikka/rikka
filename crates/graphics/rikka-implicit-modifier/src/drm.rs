use std::ffi::c_char;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd};
use std::path::Path;

use rustix::fs::{Mode, OFlags};
use rustix::io::Errno;
use rustix::ioctl::{Opcode, Setter, Updater, ioctl, opcode};

use crate::Error;

pub(crate) const GROUP: u8 = b'd';
pub(crate) const COMMAND_BASE: u8 = 0x40;

const NAME_CAPACITY: usize = 64;

#[repr(C)]
struct Version {
    major: i32,
    minor: i32,
    patch: i32,
    name_len: usize,
    name: *mut c_char,
    date_len: usize,
    date: *mut c_char,
    desc_len: usize,
    desc: *mut c_char,
}

#[repr(C)]
struct PrimeHandle {
    handle: u32,
    flags: u32,
    fd: i32,
}

#[repr(C)]
struct GemClose {
    handle: u32,
    pad: u32,
}

const VERSION: Opcode = opcode::read_write::<Version>(GROUP, 0x00);
const GEM_CLOSE: Opcode = opcode::write::<GemClose>(GROUP, 0x09);
const PRIME_FD_TO_HANDLE: Opcode = opcode::read_write::<PrimeHandle>(GROUP, 0x2e);

pub(crate) fn open(render_node: &Path) -> Result<OwnedFd, Error> {
    rustix::fs::open(render_node, OFlags::RDWR | OFlags::CLOEXEC, Mode::empty())
        .map_err(failed("open the render node"))
}

pub(crate) fn driver(device: BorrowedFd<'_>) -> Result<String, Error> {
    let mut name = [0u8; NAME_CAPACITY];
    let mut version = Version {
        major: 0,
        minor: 0,
        patch: 0,
        name_len: NAME_CAPACITY,
        name: name.as_mut_ptr().cast(),
        date_len: 0,
        date: std::ptr::null_mut(),
        desc_len: 0,
        desc: std::ptr::null_mut(),
    };
    unsafe { ioctl(device, Updater::<VERSION, Version>::new(&mut version)) }
        .map_err(failed("read the driver name"))?;
    let length = version.name_len.min(NAME_CAPACITY);
    Ok(String::from_utf8_lossy(&name[..length]).into_owned())
}

pub(crate) struct Handle<'a> {
    device: BorrowedFd<'a>,
    id: u32,
}

impl<'a> Handle<'a> {
    pub(crate) fn import(device: BorrowedFd<'a>, dmabuf: BorrowedFd<'_>) -> Result<Self, Error> {
        let mut prime = PrimeHandle {
            handle: 0,
            flags: 0,
            fd: dmabuf.as_raw_fd(),
        };
        unsafe {
            ioctl(
                device,
                Updater::<PRIME_FD_TO_HANDLE, PrimeHandle>::new(&mut prime),
            )
        }
        .map_err(failed("import the dmabuf"))?;
        Ok(Handle {
            device,
            id: prime.handle,
        })
    }

    pub(crate) fn id(&self) -> u32 {
        self.id
    }
}

impl Drop for Handle<'_> {
    fn drop(&mut self) {
        let close = GemClose {
            handle: self.id,
            pad: 0,
        };
        if let Err(error) = unsafe { ioctl(self.device, Setter::<GEM_CLOSE, GemClose>::new(close)) }
        {
            tracing::warn!("failed to close a GEM handle: {error}");
        }
    }
}

pub(crate) fn failed(action: &'static str) -> impl FnOnce(Errno) -> Error {
    move |errno| Error::Kernel {
        action,
        source: errno.into(),
    }
}
