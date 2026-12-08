use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rikka_archive::{Level, StreamCompression};
use rikka_fs::{Replace, Staged};

use crate::aligned::{Aligned, round_up};
use crate::error::Error;
use crate::image::BackupFormat;
use crate::raw::{CHUNK, capacity, logical_sector};
use crate::status::{Phase, Reporter};

const ZSTD_LEVEL: Level = Level::Precise(2);
const MOST_NUMBERED_NAMES: usize = 999;

pub(crate) fn backup(
    device: &mut File,
    to: &Path,
    format: BackupFormat,
    overwrite: bool,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    let capacity = capacity(device).map_err(read_back)?;
    let sector = logical_sector(device);
    let mut staged = Replace::new(to).stage().map_err(output)?;
    reporter.phase(Phase::Writing, Some(capacity));
    match format {
        BackupFormat::Raw => {
            sparse(device, &mut staged, capacity, sector, reporter)?;
        }
        BackupFormat::Zstd => {
            let mut encoder = StreamCompression::Zstd
                .encoder(&mut staged, ZSTD_LEVEL)
                .map_err(|error| Error::Output(error.to_string()))?;
            stream(device, &mut encoder, capacity, sector, reporter)?;
            encoder
                .finish_stream()
                .map_err(|error| Error::Output(error.to_string()))?;
        }
    }
    reporter.phase(Phase::Syncing, None);
    if overwrite {
        return staged.commit().map_err(output);
    }
    staged
        .commit_unused(free_names(to))
        .map(drop)
        .map_err(output)
}

fn free_names(to: &Path) -> impl Iterator<Item = PathBuf> + '_ {
    let name = to
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    std::iter::once(to.to_owned()).chain(
        (2..=MOST_NUMBERED_NAMES)
            .map(move |index| to.with_file_name(rikka_format::numbered_name(&name, index))),
    )
}

fn sparse(
    device: &mut File,
    staged: &mut Staged,
    capacity: u64,
    sector: usize,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    each_chunk(device, capacity, sector, reporter, |chunk| {
        if chunk.iter().all(|byte| *byte == 0) {
            let skip = i64::try_from(chunk.len()).map_err(|_| Error::Output("chunk".to_owned()))?;
            rustix::fs::seek(&*staged, rustix::fs::SeekFrom::Current(skip))
                .map_err(|error| Error::Output(error.to_string()))?;
            return Ok(());
        }
        staged.write_all(chunk).map_err(output)
    })?;
    rustix::fs::ftruncate(&*staged, capacity).map_err(|error| Error::Output(error.to_string()))
}

fn stream(
    device: &mut File,
    sink: &mut impl Write,
    capacity: u64,
    sector: usize,
    reporter: &mut Reporter,
) -> Result<(), Error> {
    each_chunk(device, capacity, sector, reporter, |chunk| {
        sink.write_all(chunk).map_err(output)
    })
}

fn each_chunk(
    device: &mut File,
    capacity: u64,
    sector: usize,
    reporter: &mut Reporter,
    mut take: impl FnMut(&[u8]) -> Result<(), Error>,
) -> Result<(), Error> {
    let mut buffer = Aligned::new(CHUNK);
    let mut done = 0;
    while done < capacity {
        reporter.check()?;
        let length = (capacity - done).min(CHUNK as u64) as usize;
        let padded = round_up(length, sector).min(buffer.len());
        device
            .read_exact(&mut buffer.as_mut_slice()[..padded])
            .map_err(read_back)?;
        take(&buffer.as_slice()[..length])?;
        done += length as u64;
        reporter.advance(done);
    }
    Ok(())
}

fn read_back(error: std::io::Error) -> Error {
    Error::ReadBack(error.to_string())
}

fn output(error: std::io::Error) -> Error {
    Error::Output(error.to_string())
}
