use std::fs::File;
use std::os::fd::AsFd;

use rustix::io::Errno;

use crate::store::Landed;
use crate::transfer::{self, Stop, report};

const RANGE: usize = 8 * 1024 * 1024;

pub(crate) enum Copied {
    Whole,
    Refused,
}

pub(crate) fn copy(
    source: &File,
    destination: impl AsFd,
    landed: &mut Landed<'_>,
) -> Result<Copied, Stop> {
    let length = source.metadata().map_err(Stop::Read)?.len();
    if rustix::fs::ioctl_ficlone(&destination, source).is_ok() {
        report(landed, length)?;
        return Ok(Copied::Whole);
    }
    if length <= transfer::CHUNK as u64 {
        return Ok(Copied::Refused);
    }
    let mut first = true;
    loop {
        match rustix::fs::copy_file_range(source, None, &destination, None, RANGE) {
            Ok(0) if first => return Ok(Copied::Refused),
            Ok(0) => return Ok(Copied::Whole),
            Ok(copied) => {
                first = false;
                report(landed, copied as u64)?;
            }
            Err(Errno::INTR) => {}
            Err(Errno::XDEV | Errno::OPNOTSUPP | Errno::INVAL | Errno::NOSYS) if first => {
                return Ok(Copied::Refused);
            }
            Err(errno) => return Err(Stop::Write(errno.into())),
        }
    }
}
