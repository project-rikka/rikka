use rikka_nt_abi::{Handle, NtStatus};

use super::arguments::{DONE, Reply};
use crate::cpu::User;
use crate::files::File;
use crate::process::Process;
use crate::signatures::{KnownLevel, level_of};

pub(super) fn get_level(
    file: Handle,
    flags: User<u32>,
    level: User<u8>,
    _thumbprint: User<u8>,
    thumbprint_len: User<u32>,
    algorithm: User<u32>,
) -> Reply {
    let object = Process::current().handles.get(file)?;
    let disk = object.expect::<File>()?.disk()?;
    let known = KnownLevel::of(disk, &disk.path()).ok_or(NtStatus::NOT_FOUND)?;
    flags.write(known.flags)?;
    level.write(known.level.number())?;
    for field in [thumbprint_len, algorithm] {
        if let Some(field) = field.given() {
            field.write(0)?;
        }
    }
    DONE
}

pub(super) fn set_level(
    flags: u32,
    _level: u32,
    sources: User<Handle>,
    source_count: u32,
    target: Handle,
) -> Reply {
    let handles = &Process::current().handles;
    let mut lowest = None;
    for source in sources.read_all(source_count as usize)? {
        let object = handles.get(source)?;
        let level = level_of(&object.expect::<File>()?.disk()?.path())?;
        lowest = Some(lowest.map_or(level, |lowest| level.min(lowest)));
    }
    let level = lowest.ok_or(NtStatus::INVALID_PARAMETER)?;
    let object = handles.get(target)?;
    let disk = object.expect::<File>()?.disk()?;
    KnownLevel { level, flags }.keep(disk, &disk.path())?;
    DONE
}

pub(super) fn set_level_extended(
    flags: u32,
    level: u32,
    sources: User<Handle>,
    source_count: u32,
    target: Handle,
    _information: User<u8>,
) -> Reply {
    set_level(flags, level, sources, source_count, target)
}
