use core::mem::size_of;
use core::ops::Range;
use core::ptr::{self, NonNull};
use core::slice;

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{PAGE_LEN, Service};

use crate::process::{self, Process};
use crate::space::{self, Rights};
use crate::status::ACCESS_VIOLATION;
use crate::{machine, memory, user};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Mdl "));

pub(crate) const IS_MAPPED: u16 = 1;
pub(crate) const HAS_LOCKED_PAGES: u16 = 2;
pub(crate) const IS_OF_POOL: u16 = 4;
const WRITES: u16 = 0x80;
const IS_OF_PROGRAM: u16 = 0x4000;

#[derive(Debug)]
#[repr(C)]
pub(crate) struct Mdl {
    pub(crate) next: *mut Mdl,
    len: u16,
    pub(crate) flags: u16,
    process: u64,
    pub(crate) mapped: u64,
    start: u64,
    pub(crate) count: u32,
    offset: u32,
}

const _: () = assert!(size_of::<Mdl>() == 0x30);

impl Mdl {
    pub(crate) unsafe fn mapped(this: *mut Self) -> u64 {
        unsafe {
            if (*this).flags & (IS_MAPPED | IS_OF_POOL) == 0 {
                map(this);
            }
            (*this).mapped
        }
    }
}

fn pages_of(address: u64, count: u32) -> usize {
    (address % PAGE_LEN + u64::from(count)).div_ceil(PAGE_LEN) as usize
}

pub(crate) fn len_for(address: u64, count: usize) -> usize {
    size_of::<Mdl>() + pages_of(address, count as u32) * size_of::<u64>()
}

pub(crate) unsafe fn build_partial(from: *mut Mdl, to: *mut Mdl, address: u64, count: u32) {
    const IS_PARTIAL: u16 = 0x10;
    unsafe {
        let base = (*from).start + u64::from((*from).offset);
        let end = base + u64::from((*from).count);
        let count = if count == 0 {
            (end - address) as u32
        } else {
            count
        };
        (*to).process = (*from).process;
        (*to).start = address & !(PAGE_LEN - 1);
        (*to).offset = (address % PAGE_LEN) as u32;
        (*to).count = count;
        (*to).flags = (*from).flags & (IS_MAPPED | HAS_LOCKED_PAGES | IS_OF_POOL) | IS_PARTIAL;
        (*to).mapped = (*from).mapped + (address - base);
        let skipped = (((*to).start - (*from).start) / PAGE_LEN) as usize;
        let frames = from.add(1).cast::<u64>().add(skipped);
        ptr::copy_nonoverlapping(frames, to.add(1).cast(), pages_of(address, count));
    }
}

pub(crate) fn allocate(address: u64, count: u32) -> Option<*mut Mdl> {
    let len = size_of::<Mdl>() + pages_of(address, count) * size_of::<u64>();
    let made = memory::take(len, TAG)?.cast::<Mdl>().as_ptr();
    unsafe {
        made.cast::<u8>().write_bytes(0, len);
        begin(made, address, count);
    }
    Some(made)
}

pub(crate) unsafe fn begin(place: *mut Mdl, address: u64, count: u32) {
    let len = size_of::<Mdl>() + pages_of(address, count) * size_of::<u64>();
    let mdl = Mdl {
        next: ptr::null_mut(),
        len: len as u16,
        flags: 0,
        process: 0,
        mapped: 0,
        start: address & !(PAGE_LEN - 1),
        count,
        offset: (address % PAGE_LEN) as u32,
    };
    unsafe { place.write(mdl) };
}

pub(crate) unsafe fn free(mdl: *mut Mdl) {
    unsafe { memory::give_back(NonNull::new_unchecked(mdl.cast())) };
}

pub(crate) unsafe fn append(to: *mut Mdl, mdl: *mut Mdl) {
    unsafe {
        let mut last = to;
        while !(*last).next.is_null() {
            last = (*last).next;
        }
        (*last).next = mdl;
    }
}

unsafe fn frames<'a>(mdl: *mut Mdl) -> &'a mut [u64] {
    unsafe {
        let address = (*mdl).start + u64::from((*mdl).offset);
        let count = pages_of(address, (*mdl).count);
        slice::from_raw_parts_mut(mdl.add(1).cast::<u64>(), count)
    }
}

pub(crate) unsafe fn find_pages(mdl: *mut Mdl) -> bool {
    unsafe {
        let start = (*mdl).start;
        for (page, frame) in (start..).step_by(PAGE_LEN as usize).zip(frames(mdl)) {
            let Some((physical, _)) = space::physical(page) else {
                return false;
            };
            *frame = physical / PAGE_LEN;
        }
        (*mdl).mapped = start + u64::from((*mdl).offset);
    }
    true
}

pub(crate) unsafe fn lock(mdl: *mut Mdl, writes: bool) -> Result<(), u32> {
    unsafe {
        let start = (*mdl).start;
        if start > user::HIGHEST_ADDRESS {
            if !find_pages(mdl) {
                return Err(ACCESS_VIOLATION);
            }
            (*mdl).flags |= HAS_LOCKED_PAGES | IS_MAPPED;
            return Ok(());
        }
        let frames = frames(mdl);
        let pages = start..start + frames.len() as u64 * PAGE_LEN;
        let mut held = 0;
        let locked = user::lock_pages(&pages, writes, |index, frame| {
            frames[index] = frame / PAGE_LEN;
            held = index + 1;
        });
        if let Err(status) = locked {
            for frame in &frames[..held] {
                user::unlock_page(frame * PAGE_LEN);
            }
            return Err(status);
        }
        (*mdl).process = process::current() as u64;
        (*mdl).flags |= HAS_LOCKED_PAGES | IS_OF_PROGRAM;
        if writes {
            (*mdl).flags |= WRITES;
        }
    }
    Ok(())
}

pub(crate) unsafe fn unlock(mdl: *mut Mdl) {
    unsafe {
        if (*mdl).flags & IS_OF_PROGRAM != 0 {
            if (*mdl).flags & IS_MAPPED != 0 {
                unmap(mdl);
            }
            for frame in frames(mdl) {
                user::unlock_page(*frame * PAGE_LEN);
            }
        }
        (*mdl).flags &= !(HAS_LOCKED_PAGES | IS_OF_PROGRAM | WRITES);
    }
}

pub(crate) unsafe fn map(mdl: *mut Mdl) -> Option<u64> {
    unsafe {
        if (*mdl).flags & (IS_MAPPED | IS_OF_POOL) != 0 {
            return Some((*mdl).mapped);
        }
        let frames = frames(mdl).iter().map(|frame| frame * PAGE_LEN);
        let first = space::map_frames(frames, Rights::DATA)?;
        (*mdl).mapped = first + u64::from((*mdl).offset);
        (*mdl).flags |= IS_MAPPED;
        Some((*mdl).mapped)
    }
}

pub(crate) unsafe fn unmap(mdl: *mut Mdl) {
    unsafe {
        let first = (*mdl).mapped & !(PAGE_LEN - 1);
        if (*mdl).flags & IS_MAPPED != 0 && first != (*mdl).start {
            space::unmap_frames(first);
            (*mdl).flags &= !IS_MAPPED;
        }
    }
}

pub(crate) unsafe fn map_for_program(mdl: *mut Mdl) -> Result<u64, u32> {
    unsafe {
        let frames = frames(mdl);
        let owner = Process::id(process::current());
        let given = [owner, frames.as_ptr() as u64, frames.len() as u64];
        let mapped = machine::serve_waiting(Service::MapIntoProcess, given)?;
        Ok(mapped + u64::from((*mdl).offset))
    }
}

pub(crate) fn unmap_of_program(address: u64) {
    let owner = unsafe { Process::id(process::current()) };
    let given = [owner, address & !(PAGE_LEN - 1), 0];
    let _ = machine::serve_waiting(Service::UnmapFromProcess, given);
}

pub(crate) fn of_new_pages(len: usize, within: Range<u64>, is_whole: bool) -> Option<*mut Mdl> {
    let count = len.div_ceil(PAGE_LEN as usize);
    let made = allocate(0, u32::try_from(count * PAGE_LEN as usize).ok()?)?;
    let mut taken = 0;
    unsafe {
        for frame in frames(made) {
            let Some(found) = space::take_frames(1, 1, within.clone()) else {
                break;
            };
            space::place_of(found).write_bytes(0, PAGE_LEN as usize);
            *frame = found / PAGE_LEN;
            taken += 1;
        }
        (*made).flags = HAS_LOCKED_PAGES;
        (*made).count = (taken * PAGE_LEN as usize) as u32;
        if taken == 0 || is_whole && taken < count {
            free_pages(made);
            free(made);
            return None;
        }
    }
    Some(made)
}

pub(crate) unsafe fn free_pages(mdl: *mut Mdl) {
    unsafe {
        unmap(mdl);
        for frame in frames(mdl) {
            space::give_back_frames(*frame * PAGE_LEN);
        }
        (*mdl).count = 0;
        (*mdl).flags &= !HAS_LOCKED_PAGES;
    }
}

pub(crate) fn describe(address: u64, count: u32) -> Option<*mut Mdl> {
    let mdl = allocate(address, count)?;
    unsafe {
        if !find_pages(mdl) {
            free(mdl);
            return None;
        }
        (*mdl).flags = IS_MAPPED | HAS_LOCKED_PAGES;
    }
    Some(mdl)
}
