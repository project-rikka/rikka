use std::ops::Range;
use std::sync::Once;

use rikka_nt_abi::memory::{
    BasicInformation, HIGHEST_USER_ADDRESS, ImageInformation, MEM_COALESCE_PLACEHOLDERS,
    MEM_COMMIT, MEM_DECOMMIT, MEM_FREE, MEM_PRESERVE_PLACEHOLDER, MEM_RELEASE,
    MEM_REPLACE_PLACEHOLDER, MEM_RESERVE, MEM_RESERVE_PLACEHOLDER, MEM_RESET, MEM_RESET_UNDO,
    MEM_TOP_DOWN, MEM_WRITE_WATCH, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_READONLY, PAGE_READWRITE, PAGE_SIZE,
    PAGE_WRITECOPY,
};
use rikka_nt_abi::{Handle, IoStatusBlock, NtStatus};
use rikka_nt_image::{STUB_LEN, redirected_stubs, restored_stubs};
use rustix::io::Errno;

use super::arguments::{DONE, Reply};
use super::object::{named, process_for, process_of};
use crate::access::right;
use crate::cpu::{User, copy_in, copy_out};
use crate::memory::{AddressSpace, Bounds, Kind, Page, Placement, Protect, Query, Reservation};
use crate::objects::may_commit;
use crate::process::Process;
use crate::session::Session;
use crate::shared_data::ENTRY_POINTER;

const BASIC: u32 = 0;
const WORKING_SET_LIST: u32 = 1;
const MAPPED_FILE: u32 = 2;
const REGION: u32 = 3;
const REGION_PRIVATE: u64 = 1;
const REGION_DATA: u64 = 1 << 1;
const REGION_IMAGE: u64 = 1 << 2;
const WORKING_SET: u32 = 4;
const IMAGE: u32 = 6;
const PRIVILEGED_BASIC: u32 = 8;
const IMAGE_EXTENSION: u32 = 14;

const ADDRESS_REQUIREMENTS: u64 = 1;
const PARAMETER_TYPE: u64 = 0xff;

pub(super) fn highest_for(zero_bits: u64) -> Result<usize, NtStatus> {
    match zero_bits {
        0 => Ok(HIGHEST_USER_ADDRESS),
        1..=20 => Ok((1usize << (32 - zero_bits)) - 1),
        21..=31 => Err(NtStatus::INVALID_PARAMETER_3),
        mask => Ok((usize::MAX >> mask.leading_zeros()).min(HIGHEST_USER_ADDRESS)),
    }
}

#[derive(Clone, Copy)]
struct Wanted {
    at: usize,
    len: usize,
    kind: u32,
    protect: u32,
    bounds: Bounds,
}

fn allocate_in(memory: &AddressSpace, wanted: Wanted) -> Result<Range<usize>, NtStatus> {
    let Wanted { at, len, kind, .. } = wanted;
    let page = at & !(PAGE_SIZE - 1);
    let end = at
        .checked_add(len)
        .and_then(|end| end.checked_next_multiple_of(PAGE_SIZE))
        .ok_or(NtStatus::INVALID_PARAMETER_4)?;
    if kind & (MEM_RESET | MEM_RESET_UNDO) != 0 {
        if kind & MEM_RESET != 0 {
            memory.discard(page, end - page)?;
        }
        return Ok(page..end);
    }
    let protect = Protect::new(wanted.protect)?;
    if kind & MEM_COMMIT != 0 {
        may_commit(Process::current(), len)?;
    }
    if kind & MEM_RESERVE != 0 || at == 0 {
        let reservation = if kind & MEM_RESERVE_PLACEHOLDER != 0 {
            Reservation::Placeholder
        } else if kind & MEM_WRITE_WATCH != 0 {
            Reservation::WatchedMemory
        } else {
            Reservation::Memory
        };
        let replaces = kind & MEM_REPLACE_PLACEHOLDER != 0;
        let placement = if replaces {
            Placement::Replace(at)
        } else if at == 0 {
            Placement::Anywhere {
                bounds: wanted.bounds,
                top_down: kind & MEM_TOP_DOWN != 0,
            }
        } else {
            Placement::At(at)
        };
        let len = if at == 0 || replaces {
            len
        } else {
            end - (at & !0xffff)
        };
        if kind & MEM_COMMIT != 0 {
            memory.allocate_for(len, placement, protect, reservation)
        } else if kind & MEM_RESERVE != 0 {
            memory.reserve(len, placement, protect, reservation)
        } else {
            Err(NtStatus::INVALID_PARAMETER_5)
        }
    } else if kind & MEM_COMMIT != 0 {
        memory.commit(page..end, protect)?;
        Ok(page..end)
    } else {
        Err(NtStatus::INVALID_PARAMETER_5)
    }
}

fn allocate_within(
    process: Handle,
    base: User<u64>,
    size: User<u64>,
    kind: u32,
    protect: u32,
    bounds: Bounds,
) -> Reply {
    let wanted = Wanted {
        at: base.read()? as usize,
        len: size.read()? as usize,
        kind,
        protect,
        bounds,
    };
    if wanted.len == 0 {
        return Err(NtStatus::INVALID_PARAMETER_4);
    }
    let range = if process == Handle::CURRENT_PROCESS {
        allocate_in(&Process::current().memory, wanted)?
    } else {
        process_for(process, right::PROCESS_CHANGE_MEMORY)?
            .within(move |process| allocate_in(&process.memory, wanted))?
    };
    base.write(range.start as u64)?;
    size.write(range.len() as u64)?;
    DONE
}

pub(super) fn allocate(
    process: Handle,
    base: User<u64>,
    zero_bits: u64,
    size: User<u64>,
    kind: u32,
    protect: u32,
) -> Reply {
    let bounds = Bounds::up_to(highest_for(zero_bits)?);
    allocate_within(process, base, size, kind, protect, bounds)
}

pub(super) fn allocate_extended(
    process: Handle,
    base: User<u64>,
    size: User<u64>,
    kind: u32,
    protect: u32,
    parameters: User<[u64; 2]>,
    parameter_count: u32,
) -> Reply {
    let bounds = bounds_wanted(parameters, parameter_count)?;
    allocate_within(process, base, size, kind, protect, bounds)
}

pub(super) fn bounds_wanted(parameters: User<[u64; 2]>, count: u32) -> Result<Bounds, NtStatus> {
    let mut bounds = Bounds::NONE;
    for index in 0..count as usize {
        let [parameter, value] = parameters.at(index).read()?;
        if parameter & PARAMETER_TYPE == ADDRESS_REQUIREMENTS {
            let [lowest, highest, alignment] = User::<[u64; 3]>::new(value).read()?;
            if alignment != 0 && !alignment.is_power_of_two() {
                return Err(NtStatus::INVALID_PARAMETER);
            }
            bounds.lowest = (lowest as usize).max(bounds.lowest);
            bounds.is_wide |= lowest != 0;
            bounds.alignment = (alignment as usize).max(bounds.alignment);
            if highest != 0 {
                bounds.highest = (highest as usize).min(HIGHEST_USER_ADDRESS);
                bounds.is_wide = true;
            }
        }
    }
    Ok(bounds)
}

fn with_committed(
    process: Handle,
    base: User<u64>,
    size: User<u64>,
    act: fn(Range<usize>) -> Result<(), Errno>,
) -> Reply {
    let (address, len) = (base.read()? as usize, size.read()? as usize);
    let range = process_for(process, right::PROCESS_CHANGE_MEMORY)?
        .within(move |process| process.memory.for_committed(address, len, act))?;
    base.write(range.start as u64)?;
    size.write(range.len() as u64)?;
    DONE
}

pub(super) fn lock(process: Handle, base: User<u64>, size: User<u64>, _kind: u32) -> Reply {
    with_committed(process, base, size, |range| {
        let locked = unsafe { rustix::mm::mlock(range.start as *mut _, range.len()) };
        if let Err(error) = locked {
            tracing::debug!(%error, "memory stays unlocked");
        }
        Ok(())
    })
}

pub(super) fn unlock(process: Handle, base: User<u64>, size: User<u64>, _kind: u32) -> Reply {
    with_committed(process, base, size, |range| unsafe {
        rustix::mm::munlock(range.start as *mut _, range.len())
    })
}

pub(super) fn flush(
    process: Handle,
    base: User<u64>,
    size: User<u64>,
    block: User<IoStatusBlock>,
) -> Reply {
    if size.read()? == 0 {
        let address = base.read()? as usize;
        if let Query::Used { run, .. } = process_of(process)?.memory.query(address) {
            size.write((run.end - address) as u64)?;
        }
    }
    with_committed(process, base, size, |range| {
        let how = rustix::mm::MsyncFlags::ASYNC;
        unsafe { rustix::mm::msync(range.start as *mut _, range.len(), how) }
    })?;
    block.write(IoStatusBlock {
        status: NtStatus::SUCCESS,
        padding: 0,
        information: 0,
    })?;
    DONE
}

pub(super) fn advise(
    process: Handle,
    class: u32,
    count: u64,
    ranges: User<[u64; 2]>,
    _from: u64,
    _len: u32,
) -> Reply {
    const PREFETCH: u32 = 0;
    const CLASS_COUNT: u32 = 8;
    if class >= CLASS_COUNT {
        return Err(NtStatus::INVALID_PARAMETER_2);
    }
    let process = process_of(process)?;
    if class == PREFETCH && process.is_current() {
        for index in 0..count as usize {
            let [base, len] = ranges.at(index).read()?;
            let start = base as usize & !(PAGE_SIZE - 1);
            let len = (base + len) as usize - start;
            let how = rustix::mm::Advice::WillNeed;
            if let Err(error) = unsafe { rustix::mm::madvise(start as *mut _, len, how) } {
                tracing::debug!(%error, "nothing to read ahead");
            }
        }
    }
    DONE
}

#[allow(clippy::too_many_arguments)]
pub(super) fn written_pages(
    process: Handle,
    flags: u32,
    base: u64,
    len: u64,
    to: User<u64>,
    count: User<u64>,
    granularity: User<u32>,
) -> Reply {
    const RESETS: u32 = 1;
    let limit = count.read()? as usize;
    let pages = process_for(process, right::PROCESS_CHANGE_MEMORY)?.within(move |process| {
        let resets = flags & RESETS != 0;
        process
            .memory
            .written(base as usize, len as usize, limit, resets)
    })?;
    let pages = pages.into_iter().map(|page| page as u64);
    to.write_all(&pages.clone().collect::<Vec<_>>())?;
    count.write(pages.len() as u64)?;
    granularity.write(PAGE_SIZE as u32)?;
    DONE
}

pub(super) fn forget_writes(process: Handle, base: u64, len: u64) -> Reply {
    process_for(process, right::PROCESS_CHANGE_MEMORY)?.within(move |process| {
        let memory = &process.memory;
        memory.forget_writes(base as usize, len as usize)
    })?;
    DONE
}

pub(super) fn flush_instructions(process: Handle, _base: u64, _len: u64) -> Reply {
    process_of(process)?;
    DONE
}

pub(super) fn flush_all_writes() -> Reply {
    use rustix::thread::{MembarrierCommand, membarrier};
    static IS_REGISTERED: Once = Once::new();
    let run = |command| {
        if let Err(error) = membarrier(command) {
            tracing::warn!(%error, "failed to order writes");
        }
    };
    IS_REGISTERED.call_once(|| run(MembarrierCommand::RegisterPrivateExpedited));
    run(MembarrierCommand::PrivateExpedited);
    DONE
}

pub(super) fn flush_writes() -> Reply {
    DONE
}

pub(super) fn are_mapped_files_same(first: u64, second: u64) -> Reply {
    const NOT_SAME_DEVICE: NtStatus = NtStatus(0xc000_00d4);
    let memory = &Process::current().memory;
    let file = |address: u64| {
        let file = memory.mapped_file(address as usize);
        file.ok_or(NtStatus::INVALID_PARAMETER)
    };
    if file(first)? == file(second)? {
        DONE
    } else {
        Err(NOT_SAME_DEVICE)
    }
}

const KEEPS_ROOM: u32 = MEM_RELEASE | MEM_PRESERVE_PLACEHOLDER;
const JOINS_ROOM: u32 = MEM_RELEASE | MEM_COALESCE_PLACEHOLDERS;

pub(super) fn free(process: Handle, base: User<u64>, size: User<u64>, kind: u32) -> Reply {
    let (address, len) = (base.read()? as usize, size.read()? as usize);
    let process = process_for(process, right::PROCESS_CHANGE_MEMORY)?;
    let range = process.within(move |process| match kind {
        MEM_DECOMMIT => process.memory.decommit(address, len),
        MEM_RELEASE => process.memory.release(address, len),
        KEEPS_ROOM => process.memory.preserve(address, len),
        JOINS_ROOM => process.memory.coalesce(address, len),
        _ => Err(NtStatus::INVALID_PARAMETER_4),
    })?;
    base.write(range.start as u64)?;
    size.write(range.len() as u64)?;
    DONE
}

pub(super) fn protect(
    process: Handle,
    base: User<u64>,
    size: User<u64>,
    value: u32,
    previous: User<u32>,
) -> Reply {
    let value = Protect::new(value)?;
    let (address, len) = (base.read()? as usize, size.read()? as usize);
    let (range, before) = process_for(process, right::PROCESS_CHANGE_MEMORY)?
        .within(move |process| process.memory.protect(address, len, value))?;
    base.write(range.start as u64)?;
    size.write(range.len() as u64)?;
    previous.write(before.bits())?;
    DONE
}

fn reply<T: rikka_nt_abi::Plain>(value: T, to: User<u8>, len: u64, returned: User<u64>) -> Reply {
    if (len as usize) < size_of::<T>() {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    to.cast().write(value)?;
    if let Some(returned) = returned.given() {
        returned.write(size_of::<T>() as u64)?;
    }
    DONE
}

fn len_for_region(len: u64) -> Option<usize> {
    let words = (len / 8).min(6) as usize;
    (words >= 3).then_some(words)
}

fn query_working_set(memory: &AddressSpace, pages: User<[u64; 2]>, len: u64) -> Reply {
    for index in 0..len as usize / size_of::<[u64; 2]>() {
        let page = pages.at(index);
        let [address, _] = page.read()?;
        let is_present = matches!(
            memory.query(address as usize),
            Query::Used {
                page: Page::Committed(_),
                ..
            }
        );
        page.write([address, is_present.into()])?;
    }
    DONE
}

fn working_set_block(kind: Kind, page: Page) -> Option<u64> {
    const ONE_SHARER: u64 = 1 << 5;
    const SHARED: u64 = 1 << 8;
    let Page::Committed(protect) = page else {
        return None;
    };
    if protect.bits() & PAGE_GUARD != 0 {
        return None;
    }
    let protection = match protect.bits() & 0xff {
        PAGE_READONLY => 1,
        PAGE_EXECUTE => 2,
        PAGE_EXECUTE_READ => 3,
        PAGE_READWRITE => 4,
        PAGE_WRITECOPY => 5,
        PAGE_EXECUTE_READWRITE => 6,
        PAGE_EXECUTE_WRITECOPY => 7,
        _ => return None,
    };
    let shared = if kind == Kind::Private { 0 } else { SHARED };
    Some(protection | ONE_SHARER | shared)
}

fn working_set_list(memory: &AddressSpace) -> Vec<u64> {
    let mut list = vec![0];
    let mut at = 0;
    while at <= HIGHEST_USER_ADDRESS {
        at = match memory.query(at) {
            Query::Free(range) => range.end,
            Query::Used {
                kind, run, page, ..
            } => {
                if let Some(block) = working_set_block(kind, page) {
                    let pages = run.clone().step_by(PAGE_SIZE);
                    list.extend(pages.map(|page| page as u64 | block));
                }
                run.end
            }
        };
    }
    list[0] = list.len() as u64 - 1;
    list
}

fn query_working_set_list(
    memory: &AddressSpace,
    to: User<u64>,
    len: u64,
    returned: User<u64>,
) -> Reply {
    if len < 8 {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let list = working_set_list(memory);
    let size = size_of_val(list.as_slice()) as u64;
    if len < size {
        to.write(list[0])?;
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    to.write_all(&list)?;
    if let Some(returned) = returned.given() {
        returned.write(size)?;
    }
    DONE
}

pub(super) fn query(
    process: Handle,
    address: u64,
    class: u32,
    to: User<u8>,
    len: u64,
    returned: User<u64>,
) -> Reply {
    if address as usize > HIGHEST_USER_ADDRESS {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let process = process_of(process)?;
    let memory = &process.memory;
    let len_given = len;
    if class == WORKING_SET_LIST {
        return query_working_set_list(memory, to.cast(), len, returned);
    }
    if class == WORKING_SET {
        return query_working_set(memory, to.cast(), len);
    }
    if class == MAPPED_FILE {
        let file = memory
            .mapped_file(address as usize)
            .ok_or(NtStatus::INVALID_PARAMETER)?;
        let name = Session::current().device_path(&file);
        return named(to, 16, &name).reply_wide(to, len, returned);
    }
    if class == IMAGE_EXTENSION {
        let extension = to.cast::<u32>().read()?;
        return reply([u64::from(extension), 0, 0], to, len, returned);
    }
    let found = memory.query(address as usize);
    match class {
        BASIC | PRIVILEGED_BASIC => {
            let information = match found {
                Query::Free(range) => BasicInformation {
                    base_address: range.start as u64,
                    region_size: range.len() as u64,
                    state: MEM_FREE,
                    protect: PAGE_NOACCESS,
                    ..BasicInformation::default()
                },
                Query::Used {
                    allocation_base,
                    allocation_protect,
                    kind,
                    run,
                    page,
                } => {
                    let (state, protect) = match page {
                        Page::Reserved => (MEM_RESERVE, 0),
                        Page::Committed(protect) => (MEM_COMMIT, protect.bits()),
                    };
                    BasicInformation {
                        base_address: run.start as u64,
                        allocation_base: allocation_base as u64,
                        allocation_protect: allocation_protect.bits(),
                        region_size: run.len() as u64,
                        state,
                        protect,
                        kind: kind.code(),
                        ..BasicInformation::default()
                    }
                }
            };
            reply(information, to, len, returned)
        }
        REGION => {
            let Query::Used {
                allocation_base,
                allocation_protect,
                kind,
                ..
            } = found
            else {
                return Err(NtStatus::INVALID_PARAMETER);
            };
            let kind = match kind {
                Kind::Private => REGION_PRIVATE,
                Kind::Mapped => REGION_DATA,
                Kind::Image => REGION_IMAGE,
            };
            let (len, committed) = memory.region_sizes(allocation_base);
            let protect = u64::from(allocation_protect.bits()) | kind << 32;
            let fields = [
                allocation_base as u64,
                protect,
                len as u64,
                committed as u64,
                0,
                0,
            ];
            match len_for_region(len_given) {
                Some(count) => {
                    to.cast().write_all(&fields[..count])?;
                    if let Some(returned) = returned.given() {
                        returned.write(count as u64 * 8)?;
                    }
                    DONE
                }
                None => Err(NtStatus::INFO_LENGTH_MISMATCH),
            }
        }
        IMAGE => {
            let Query::Used {
                allocation_base,
                kind: Kind::Image,
                ..
            } = found
            else {
                return Err(NtStatus::INVALID_PARAMETER);
            };
            let (size, _) = memory.region_sizes(allocation_base);
            let information = ImageInformation {
                image_base: allocation_base as u64,
                size_of_image: size as u64,
                ..ImageInformation::default()
            };
            reply(information, to, len, returned)
        }
        class => {
            tracing::warn!(class, "unknown memory information");
            Err(NtStatus::INVALID_INFO_CLASS)
        }
    }
}

fn transfer(from: u64, to: u64, len: u64, done: User<u64>) -> Reply {
    const CHUNK: usize = 0x1_0000;
    let mut chunk = vec![0; CHUNK.min(len as usize)];
    let mut copied = 0;
    let mut outcome = Ok(NtStatus::SUCCESS);
    while copied < len {
        let within = PAGE_SIZE as u64 - (from + copied) % PAGE_SIZE as u64;
        let part = (len - copied).min(CHUNK as u64);
        let mut piece = part as usize;
        if copy_in(from + copied, &mut chunk[..piece]).is_err() {
            piece = part.min(within) as usize;
            if copy_in(from + copied, &mut chunk[..piece]).is_err() {
                outcome = Err(NtStatus::PARTIAL_COPY);
                break;
            }
        }
        if copy_out(to + copied, &chunk[..piece]).is_err() {
            outcome = Err(NtStatus::PARTIAL_COPY);
            break;
        }
        copied += piece as u64;
    }
    if let Some(done) = done.given() {
        done.write(copied)?;
    }
    outcome
}

pub(crate) fn copy_from(process: &Process, from: u64, to: &mut [u8]) -> Result<(), NtStatus> {
    process
        .read_memory(from, to)
        .map_err(|_| NtStatus::PARTIAL_COPY)
}

fn transfer_beyond(
    process: &Process,
    (own, other): (u64, u64),
    len: u64,
    done: User<u64>,
    writes: bool,
) -> Reply {
    const CHUNK: u64 = 0x10_0000;
    let mut copied = 0;
    let mut outcome = Ok(NtStatus::SUCCESS);
    let call = if writes {
        libc::process_vm_writev
    } else {
        libc::process_vm_readv
    };
    while copied < len {
        let part = |at: u64| libc::iovec {
            iov_base: (at + copied) as *mut _,
            iov_len: (len - copied).min(CHUNK) as usize,
        };
        let (own, other) = (part(own), part(other));
        let moved = unsafe { call(process.host_id(), &raw const own, 1, &raw const other, 1, 0) };
        if moved <= 0 {
            outcome = Err(NtStatus::PARTIAL_COPY);
            break;
        }
        copied += moved as u64;
    }
    if let Some(done) = done.given() {
        done.write(copied)?;
    }
    translate_stubs(process, (own, other), copied, writes)?;
    outcome
}

fn translate_stubs(
    process: &Process,
    (own, other): (u64, u64),
    len: u64,
    writes: bool,
) -> Result<(), NtStatus> {
    const LONGEST_CODE: u64 = 0x40_0000;
    if !(STUB_LEN as u64..=LONGEST_CODE).contains(&len) {
        return Ok(());
    }
    let bytes = User::<u8>::new(own).read_all(len as usize)?;
    if !writes {
        for (at, stub) in restored_stubs(&bytes) {
            copy_out(own + at as u64, &stub)?;
        }
        return Ok(());
    }
    for (at, stub) in redirected_stubs(&bytes, ENTRY_POINTER) {
        let from = libc::iovec {
            iov_base: stub.as_ptr().cast_mut().cast(),
            iov_len: stub.len(),
        };
        let to = libc::iovec {
            iov_base: (other + at as u64) as *mut _,
            iov_len: stub.len(),
        };
        let written = unsafe { libc::process_vm_writev(process.host_id(), &from, 1, &to, 1, 0) };
        if written != stub.len() as isize {
            return Err(NtStatus::PARTIAL_COPY);
        }
    }
    Ok(())
}

pub(super) fn exchange(
    process: &Process,
    (own, other): (u64, u64),
    len: u64,
    done: User<u64>,
    writes: bool,
) -> Reply {
    match (process.is_current(), writes) {
        (true, true) => transfer(own, other, len, done),
        (true, false) => transfer(other, own, len, done),
        (false, _) => transfer_beyond(process, (own, other), len, done, writes),
    }
}

pub(super) fn read(process: Handle, from: u64, to: u64, len: u64, done: User<u64>) -> Reply {
    let process = process_for(process, right::PROCESS_READ_MEMORY)?;
    exchange(&process, (to, from), len, done, false)
}

pub(super) fn write(process: Handle, to: u64, from: u64, len: u64, done: User<u64>) -> Reply {
    let process = process_for(process, right::PROCESS_WRITE_MEMORY)?;
    exchange(&process, (from, to), len, done, true)
}

pub(super) fn read_extended(
    process: Handle,
    from: u64,
    to: u64,
    len: u64,
    done: User<u64>,
    _flags: u32,
) -> Reply {
    read(process, from, to, len, done)
}
