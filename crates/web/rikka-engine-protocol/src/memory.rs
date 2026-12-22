use std::fs::File;
use std::io::{self, Write};
use std::os::fd::{AsFd, OwnedFd};

use rustix::fs::{MemfdFlags, fstat, memfd_create};

const LARGEST: usize = 256 * 1024 * 1024;

pub fn write(data: &[u8]) -> io::Result<OwnedFd> {
    let mut file = File::from(memfd_create("rikka-data", MemfdFlags::CLOEXEC)?);
    file.write_all(data)?;
    Ok(file.into())
}

pub fn read(file: impl AsFd) -> io::Result<Vec<u8>> {
    let length = usize::try_from(fstat(&file)?.st_size).unwrap_or(usize::MAX);
    if length > LARGEST {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    read_prefix(file, length)
}

pub fn read_prefix(file: impl AsFd, length: usize) -> io::Result<Vec<u8>> {
    let mut data = vec![0; length];
    let mut filled = 0;
    while filled < length {
        match rustix::io::pread(&file, &mut data[filled..], filled as u64) {
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(read) => filled += read,
            Err(rustix::io::Errno::INTR) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(data)
}
