use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

use sha2::{Digest, Sha256};

use crate::aligned::{ALIGNMENT, Aligned, round_up};
use crate::error::Error;
use crate::source::Source;
use crate::status::{Phase, Reporter};

pub(crate) const CHUNK: usize = 4 * 1024 * 1024;
const DEFAULT_SECTOR: usize = 512;

pub(crate) struct Written {
    length: u64,
    digests: Vec<[u8; 32]>,
}

pub(crate) fn write(
    source: &mut Source,
    device: &mut File,
    reporter: &mut Reporter,
) -> Result<Written, Error> {
    let capacity = capacity(device).map_err(write_error)?;
    let sector = logical_sector(device);
    let mut buffer = Aligned::new(CHUNK);
    let mut written = Written {
        length: 0,
        digests: Vec::new(),
    };
    reporter.phase(Phase::Writing, Some(source.total()));
    loop {
        reporter.check()?;
        let filled = source.fill(buffer.as_mut_slice())?;
        if filled == 0 {
            break;
        }
        let reached = written.length + filled as u64;
        if reached > capacity {
            return Err(Error::TooLarge {
                image: reached,
                capacity,
            });
        }
        written.digests.push(digest(&buffer.as_slice()[..filled]));
        let padded = round_up(filled, sector).min(buffer.len());
        buffer.as_mut_slice()[filled..padded].fill(0);
        device
            .write_all(&buffer.as_slice()[..padded])
            .map_err(write_error)?;
        written.length = reached;
        reporter.advance(source.consumed());
    }
    reporter.phase(Phase::Syncing, None);
    device.sync_all().map_err(write_error)?;
    Ok(written)
}

pub(crate) fn verify(
    device: &mut File,
    written: &Written,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    let sector = logical_sector(device);
    let mut buffer = Aligned::new(CHUNK);
    reporter.phase(Phase::Verifying, Some(written.length));
    device.seek(SeekFrom::Start(0)).map_err(read_back)?;
    let mut done = 0;
    for expected in &written.digests {
        reporter.check()?;
        let length = (written.length - done).min(CHUNK as u64) as usize;
        let padded = round_up(length, sector).min(buffer.len());
        device
            .read_exact(&mut buffer.as_mut_slice()[..padded])
            .map_err(read_back)?;
        if digest(&buffer.as_slice()[..length]) != *expected {
            return Err(Error::Mismatch { offset: done });
        }
        done += length as u64;
        reporter.advance(done);
    }
    Ok(())
}

pub(crate) fn capacity(device: &mut File) -> std::io::Result<u64> {
    let capacity = device.seek(SeekFrom::End(0))?;
    device.seek(SeekFrom::Start(0))?;
    Ok(capacity)
}

pub(crate) fn logical_sector(device: &File) -> usize {
    match rustix::fs::ioctl_blksszget(device) {
        Ok(size) => usize::try_from(size)
            .ok()
            .filter(|size| size.is_power_of_two() && *size <= ALIGNMENT)
            .unwrap_or(ALIGNMENT),
        Err(rustix::io::Errno::NOTTY) => DEFAULT_SECTOR,
        Err(error) => {
            tracing::warn!(%error, "failed to read the logical sector size");
            ALIGNMENT
        }
    }
}

fn digest(bytes: &[u8]) -> [u8; 32] {
    let mut digest = [0; 32];
    digest.copy_from_slice(&Sha256::digest(bytes));
    digest
}

fn write_error(error: std::io::Error) -> Error {
    Error::Write(error.to_string())
}

fn read_back(error: std::io::Error) -> Error {
    Error::ReadBack(error.to_string())
}
