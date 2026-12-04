mod framing;
mod objects;
mod round_trip;
mod wire;

use std::os::fd::OwnedFd;

use rustix::fs::{MemfdFlags, memfd_create};

fn memfd(marker: u8) -> OwnedFd {
    let fd = memfd_create("wire-test", MemfdFlags::CLOEXEC).unwrap();
    rustix::io::write(&fd, &[marker]).unwrap();
    fd
}

fn marker(fd: &OwnedFd) -> u8 {
    let mut byte = [0u8];
    rustix::io::pread(fd, &mut byte, 0).unwrap();
    byte[0]
}
