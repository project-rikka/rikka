use core::arch::naked_asm;
use core::ptr::{self, NonNull};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::PAGE_LEN;

use super::affinity::GroupAffinity;
use super::{kernel, system};
use crate::deferred::{self, Call};
use crate::dispatcher::{self, Header};
use crate::exports::zw;
use crate::space::{self, Rights};
use crate::status::{
    INFO_LENGTH_MISMATCH, INSUFFICIENT_RESOURCES, INVALID_PARAMETER, NOT_SUPPORTED, SUCCESS,
};
use crate::thread::Thread;
use crate::{broadcast, exception, memory, processor, time};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Proc"));
const ANY_GROUP: u16 = 0xffff;
const INVALID_NUMBER: u32 = u32::MAX;

#[repr(C)]
pub(super) struct Number {
    group: u16,
    number: u8,
    reserved: u8,
}

pub(super) unsafe extern "win64" fn current(to: *mut Number) -> u32 {
    let number = processor::number();
    if let Some(to) = unsafe { to.as_mut() } {
        *to = Number {
            group: 0,
            number: number as u8,
            reserved: 0,
        };
    }
    number
}

pub(super) unsafe extern "win64" fn count_in(group: u16) -> u32 {
    if group == 0 || group == ANY_GROUP {
        processor::online()
    } else {
        0
    }
}

pub(super) extern "win64" fn group_count() -> u16 {
    1
}

pub(super) unsafe extern "win64" fn affinity_of_group(group: u16) -> u64 {
    if group == 0 { processor::all_mask() } else { 0 }
}

pub(super) unsafe extern "win64" fn number_of(index: u32, to: *mut Number) -> u32 {
    if index >= processor::online() {
        return INVALID_PARAMETER;
    }
    unsafe {
        to.write(Number {
            group: 0,
            number: index as u8,
            reserved: 0,
        });
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn index_of(number: *const Number) -> u32 {
    let Number { group, number, .. } = unsafe { number.read() };
    if group == 0 && u32::from(number) < processor::online() {
        number.into()
    } else {
        INVALID_NUMBER
    }
}

pub(super) unsafe extern "win64" fn set_affinity(
    wanted: *const GroupAffinity,
    before: *mut GroupAffinity,
) {
    unsafe {
        let old = kernel::set_affinity((*wanted).processors);
        if let Some(before) = before.as_mut() {
            *before = GroupAffinity::of(old);
        }
    }
}

pub(super) unsafe extern "win64" fn restore_affinity(before: *const GroupAffinity) {
    unsafe { kernel::restore_affinity((*before).processors) };
}

pub(super) unsafe extern "win64" fn set_target(call: *mut Call, number: *const Number) -> u32 {
    let index = unsafe { index_of(number) };
    if index == INVALID_NUMBER {
        return INVALID_PARAMETER;
    }
    unsafe { Call::set_target(call, index as u16) };
    SUCCESS
}

pub(super) extern "win64" fn highest_node() -> u16 {
    0
}

pub(super) unsafe extern "win64" fn affinity_of_node(
    node: u16,
    to: *mut GroupAffinity,
    count: *mut u16,
) {
    unsafe {
        if let Some(to) = to.as_mut() {
            *to = GroupAffinity::of(if node == 0 { processor::all_mask() } else { 0 });
        }
        if let Some(count) = count.as_mut() {
            *count = processor::online() as u16;
        }
    }
}

fn known_relationships(kind: u32) -> Result<(NonNull<u8>, usize), u32> {
    const LOGICAL_PROCESSORS: u64 = 107;
    let mut len = 0_u32;
    let ask = |to: u64, len: &mut u32| {
        let room = u64::from(*len);
        let kind = (&raw const kind) as u64;
        let given = [LOGICAL_PROCESSORS, kind, 4, to, room, &raw mut *len as u64];
        system::invoke(zw!("ZwQuerySystemInformationEx"), &given)
    };
    let status = ask(0, &mut len);
    if status != INFO_LENGTH_MISMATCH {
        return Err(status);
    }
    let room = memory::take(len as usize, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
    match ask(room.as_ptr() as u64, &mut len) {
        SUCCESS => Ok((room, len as usize)),
        status => {
            unsafe { memory::give_back(room) };
            Err(status)
        }
    }
}

unsafe fn is_about(entry: *const u8, number: u8) -> bool {
    const CACHE: u32 = 2;
    const GROUP: u32 = 4;
    const MASK_AT: usize = 32;
    const MASK_OF_CACHE_AT: usize = 40;
    let kind = unsafe { entry.cast::<u32>().read() };
    let mask_at = if kind == CACHE {
        MASK_OF_CACHE_AT
    } else {
        MASK_AT
    };
    let mask = unsafe { entry.add(mask_at).cast::<u64>().read() };
    kind == GROUP || mask & 1 << number != 0
}

pub(super) unsafe extern "win64" fn relationship(
    number: *const Number,
    kind: u32,
    to: *mut u8,
    len: *mut u32,
) -> u32 {
    const LEN_AT: usize = 4;
    let (known, known_len) = match known_relationships(kind) {
        Ok(known) => known,
        Err(status) => return status,
    };
    unsafe {
        let number = number.as_ref().map(|number| number.number);
        let room = len.read() as usize;
        let (mut at, mut needed) = (0, 0);
        while at < known_len {
            let entry = known.as_ptr().add(at);
            let entry_len = entry.add(LEN_AT).cast::<u32>().read() as usize;
            if number.is_none_or(|number| is_about(entry, number)) {
                if needed + entry_len <= room {
                    ptr::copy_nonoverlapping(entry, to.add(needed), entry_len);
                }
                needed += entry_len;
            }
            at += entry_len.max(size_of::<u64>());
        }
        memory::give_back(known);
        len.write(needed as u32);
        if needed <= room {
            SUCCESS
        } else {
            INFO_LENGTH_MISMATCH
        }
    }
}

pub(super) unsafe extern "win64" fn call_everywhere(
    routine: broadcast::Routine,
    argument: u64,
) -> u64 {
    unsafe { broadcast::call_everywhere(routine, argument) }
}

pub(super) unsafe extern "win64" fn defer_everywhere(routine: deferred::Routine, context: *mut u8) {
    unsafe { broadcast::defer_everywhere(routine, context) };
}

pub(super) unsafe extern "win64" fn note_done(meeting: u64) {
    unsafe { broadcast::note_done(meeting) };
}

pub(super) unsafe extern "win64" fn meet(meeting: u64) -> u8 {
    unsafe { broadcast::meet(meeting) }.into()
}

type Callout = unsafe extern "win64" fn(*mut u8);

#[unsafe(naked)]
unsafe extern "win64" fn call_on(_stack: u64, _callout: Callout, _parameter: *mut u8) {
    naked_asm!(
        "push rbp",
        "mov rbp, rsp",
        "mov rsp, rcx",
        "sub rsp, 32",
        "mov rax, rdx",
        "mov rcx, r8",
        "call rax",
        "mov rsp, rbp",
        "pop rbp",
        "ret",
    )
}

pub(super) unsafe extern "win64" fn call_with_room(
    callout: Callout,
    parameter: *mut u8,
    len: usize,
    _waits: u8,
    _context: *mut u8,
) -> u32 {
    const KEPT: u64 = 0x1000;
    const LEAST_PAGES: usize = 6;
    unsafe {
        let thread = Thread::current();
        let here = (&raw const thread) as u64;
        let (limit, _) = Thread::stack(thread);
        if here.saturating_sub(limit) > len as u64 + KEPT {
            callout(parameter);
            return SUCCESS;
        }
        let pages = (len.div_ceil(PAGE_LEN as usize) + 1).max(LEAST_PAGES);
        let Some(stack) = space::take(pages, Rights::DATA) else {
            return INSUFFICIENT_RESOURCES;
        };
        let first = stack.as_ptr() as u64;
        let top = first + pages as u64 * PAGE_LEN;
        let before = Thread::replace_stack(thread, (first, top));
        exception::apart(|| call_on(top, callout, parameter));
        Thread::replace_stack(thread, before);
        space::give_back(NonNull::new_unchecked(stack.as_ptr()));
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn call_with_room_plainly(
    callout: Callout,
    parameter: *mut u8,
    len: usize,
) -> u32 {
    unsafe { call_with_room(callout, parameter, len, 1, core::ptr::null_mut()) }
}

pub(super) extern "win64" fn watchdog_information(_to: *mut u8) -> u32 {
    NOT_SUPPORTED
}

pub(super) unsafe extern "win64" fn cycle_time(_thread: *mut Thread, now: *mut u64) -> u64 {
    let counter = time::counter();
    if let Some(now) = unsafe { now.as_mut() } {
        *now = counter;
    }
    counter
}

pub(super) unsafe extern "win64" fn wait_cancellably(
    object: *mut Header,
    timeout: *const i64,
    _irp: u64,
) -> u32 {
    unsafe { kernel::wait_for_one(object, 0, 0, 0, timeout) }
}

pub(super) unsafe extern "win64" fn yield_now() -> u32 {
    unsafe { dispatcher::wait(&[], false, core::ptr::null_mut(), Some(0)) };
    SUCCESS
}

pub(super) unsafe extern "win64" fn thread_priority(thread: *const Thread) -> i32 {
    unsafe { (*thread).priority() }.into()
}

pub(super) unsafe extern "win64" fn set_priority_as_is(thread: *mut Thread, priority: i32) -> i32 {
    unsafe { kernel::set_priority(thread, priority) }
}

pub(super) extern "win64" fn current_plainly() -> u32 {
    processor::number()
}

pub(super) extern "win64" fn count() -> u32 {
    processor::online()
}

pub(super) unsafe extern "win64" fn wait_many_cancellably(
    count: u32,
    objects: *const *mut Header,
    kind: u32,
    timeout: *const i64,
    blocks: *mut dispatcher::WaitBlock,
    _irp: u64,
) -> u32 {
    unsafe { kernel::wait_for_many(count, objects, kind, 0, 0, 0, timeout, blocks) }
}

pub(super) extern "win64" fn allocate_stack(_is_large: u8) -> *mut u8 {
    const PAGES: usize = 6;
    space::take(PAGES, Rights::DATA).map_or(core::ptr::null_mut(), NonNull::as_ptr)
}

pub(super) unsafe extern "win64" fn free_stack(stack: *mut u8) {
    if let Some(stack) = NonNull::new(stack) {
        space::give_back(stack);
    }
}
