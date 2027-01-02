use core::mem::{MaybeUninit, size_of};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicI64, AtomicU64, Ordering};

use rikka_nt_executive::Tag;

use super::security::{Descriptor, assign, len, sid_len};
use super::tokens::{
    FILE_MAPPING, Subject, capture_subject_of, check_access, effective, may_open, release_subject,
};
use super::{pool, process as processes, system};
use crate::driver::UnicodeString;
use crate::exports::zw;
use crate::process::{self, Process};
use crate::status::{
    BUFFER_TOO_SMALL, INFO_LENGTH_MISMATCH, INSUFFICIENT_RESOURCES, NOT_FOUND, SUCCESS,
};
use crate::thread::Thread;
use crate::{foreign, memory, object};

const TAG: Tag = Tag(u32::from_le_bytes(*b"SeAc"));

mod class {
    pub(super) const USER: u64 = 1;
    pub(super) const GROUPS: u64 = 2;
}

#[repr(C)]
#[derive(Default)]
struct PrivilegeRoom {
    count: u32,
    control: u32,
    privileges: [[u32; 3]; 3],
}

#[repr(C)]
pub(super) struct AccessState {
    id: u64,
    is_evaluated: u8,
    is_audited: u8,
    is_audited_on_close: u8,
    owns_privileges: u8,
    flags: u32,
    remaining: u32,
    granted: u32,
    original: u32,
    subject: Subject,
    descriptor: *mut u8,
    more: *mut MoreState,
    privileges: PrivilegeRoom,
    audits_privileges: u8,
    object_name: UnicodeString,
    type_name: UnicodeString,
}

#[repr(C)]
pub(super) struct MoreState {
    privileges: *mut PrivilegeRoom,
    mapping: [u32; 4],
    audited: u32,
    most_audited: u32,
    transaction: [u64; 2],
    descriptors: [*mut u8; 3],
    give_back: u64,
    lock: u64,
    reasons: [u32; 32],
    stages: u8,
}

const _: () = assert!(size_of::<AccessState>() == 0xa0);
const _: () = assert!(size_of::<MoreState>() == 0xe0);

fn without_generic(wanted: u32, mapping: [u32; 4]) -> u32 {
    const FIRST_GENERIC: u32 = 31;
    const SPECIFIC: u32 = 0x0fff_ffff;
    let mapped = mapping
        .into_iter()
        .enumerate()
        .filter_map(|(index, rights)| {
            (wanted & 1 << (FIRST_GENERIC - index as u32) != 0).then_some(rights)
        });
    mapped.fold(wanted & SPECIFIC, |rights, more| rights | more)
}

pub(super) unsafe extern "win64" fn create_state(
    state: *mut AccessState,
    more: *mut MoreState,
    wanted: u32,
    mapping: *const [u32; 4],
) -> u32 {
    let (thread, process) = (Thread::current(), process::current());
    unsafe { create_state_of(thread, process, state, more, wanted, mapping) }
}

pub(super) unsafe extern "win64" fn create_state_of(
    thread: *mut Thread,
    process: *mut Process,
    state: *mut AccessState,
    more: *mut MoreState,
    wanted: u32,
    mapping: *const [u32; 4],
) -> u32 {
    const MAY_TRAVERSE: u32 = 1;
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    unsafe {
        state.write_bytes(0, 1);
        more.write_bytes(0, 1);
        let mapping = mapping.as_ref().copied();
        let wanted = mapping.map_or(wanted, |mapping| without_generic(wanted, mapping));
        capture_subject_of(thread, process, &raw mut (*state).subject);
        (*state).id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        (*state).flags = MAY_TRAVERSE;
        (*state).remaining = wanted;
        (*state).original = wanted;
        (*state).more = more;
        (*more).mapping = mapping.unwrap_or_default();
        (*more).privileges = &raw mut (*state).privileges;
    }
    SUCCESS
}

#[repr(C)]
struct Context {
    quality: u64,
    state: *mut AccessState,
    wanted: u32,
    options: u32,
}

pub(crate) unsafe fn with_context<T>(
    checked: Option<NonNull<u8>>,
    wanted: u32,
    options: u32,
    act: impl FnOnce(u64) -> Result<T, u32>,
) -> Result<T, u32> {
    let mut state = MaybeUninit::<AccessState>::uninit();
    let mut more = MaybeUninit::<MoreState>::uninit();
    let state = state.as_mut_ptr();
    unsafe {
        create_state(state, more.as_mut_ptr(), wanted, &raw const FILE_MAPPING);
        let may = checked.map_or(Ok(()), |object| {
            may_open(object, &raw const (*state).subject, wanted)?;
            (*state).granted = (*state).remaining;
            (*state).remaining = 0;
            Ok(())
        });
        let context = Context {
            quality: 0,
            state,
            wanted,
            options,
        };
        let done = may.and_then(|()| act((&raw const context) as u64));
        delete_state(state);
        done
    }
}

pub(super) unsafe extern "win64" fn delete_state(state: *mut AccessState) {
    unsafe {
        if (*state).owns_privileges != 0 {
            pool::free((*(*state).more).privileges.cast());
        }
        for name in [(*state).object_name, (*state).type_name] {
            if !name.letters.is_null() {
                pool::free(name.letters.cast());
            }
        }
        release_subject(&raw mut (*state).subject);
    }
}

pub(super) unsafe extern "win64" fn check_with_hint(
    descriptor: *const u8,
    _hint: u32,
    subject: *const Subject,
    is_locked: u8,
    wanted: u32,
    granted_before: u32,
    privileges: *mut *mut u8,
    mapping: *const u32,
    mode: u8,
    granted: *mut u32,
    status: *mut u32,
) -> u8 {
    unsafe {
        check_access(
            descriptor,
            subject,
            is_locked,
            wanted,
            granted_before,
            privileges,
            mapping,
            mode,
            granted,
            status,
        )
    }
}

pub(super) unsafe extern "win64" fn assign_for_type(
    parent: *const Descriptor,
    wanted: *const Descriptor,
    to: *mut *mut u8,
    _kind: *const u8,
    is_directory: u8,
    _inheritance: u32,
    subject: *const u8,
    mapping: *const u32,
    pool: u32,
) -> u32 {
    unsafe { assign(parent, wanted, to, is_directory, subject, mapping, pool) }
}

pub(super) unsafe extern "win64" fn audit_open(
    _kind: *const UnicodeString,
    _object: *const u8,
    _name: *const UnicodeString,
    _descriptor: *const Descriptor,
    _state: *const AccessState,
    _is_new: u8,
    _is_granted: u8,
    _mode: u8,
    is_audited_on_close: *mut u8,
) {
    if let Some(is_audited) = unsafe { is_audited_on_close.as_mut() } {
        *is_audited = 0;
    }
}

pub(super) unsafe extern "win64" fn is_audited(_handle: u64, to: *mut u8) -> u32 {
    unsafe { to.write(0) };
    SUCCESS
}

#[repr(C, align(16))]
struct Shared {
    references: AtomicI64,
}

fn shared_of(descriptor: NonNull<u8>) -> NonNull<Shared> {
    unsafe { descriptor.cast::<Shared>().sub(1) }
}

pub(super) unsafe extern "win64" fn share_descriptor(
    from: *const Descriptor,
    to: *mut *mut u8,
    count: u32,
) -> u32 {
    unsafe {
        let len = len(from) as usize;
        let Some(made) = memory::take(size_of::<Shared>() + len, TAG) else {
            return INSUFFICIENT_RESOURCES;
        };
        made.cast::<Shared>().write(Shared {
            references: AtomicI64::new(count.into()),
        });
        let descriptor = made.add(size_of::<Shared>()).as_ptr();
        ptr::copy_nonoverlapping(from.cast::<u8>(), descriptor, len);
        to.write(descriptor);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn keep_descriptor(descriptor: NonNull<u8>, count: u32) {
    let shared = unsafe { shared_of(descriptor).as_ref() };
    shared.references.fetch_add(count.into(), Ordering::Relaxed);
}

pub(super) unsafe extern "win64" fn leave_descriptor(descriptor: NonNull<u8>, count: u32) {
    let shared = shared_of(descriptor);
    let count = i64::from(count);
    let before = unsafe { shared.as_ref() }
        .references
        .fetch_sub(count, Ordering::AcqRel);
    if before == count {
        unsafe { memory::give_back(shared.cast()) };
    }
}

struct Known(NonNull<u8>);

impl Known {
    fn of(token: u64, class: u64) -> Result<Self, u32> {
        let mut needed = 0_u32;
        let ask = |to: u64, len: u32, needed: &mut u32| {
            let given = [token, class, to, len.into(), &raw mut *needed as u64];
            system::invoke(zw!("ZwQueryInformationToken"), &given)
        };
        match ask(0, 0, &mut needed) {
            INFO_LENGTH_MISMATCH | BUFFER_TOO_SMALL => {}
            status => return Err(status),
        }
        let room = memory::take(needed as usize, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
        let known = Self(room);
        match ask(room.as_ptr() as u64, needed, &mut needed) {
            SUCCESS => Ok(known),
            status => Err(status),
        }
    }
}

impl Drop for Known {
    fn drop(&mut self) {
        unsafe { memory::give_back(self.0) };
    }
}

unsafe fn is_same_sid(first: *const u8, second: *const u8) -> bool {
    unsafe {
        let len = sid_len(first) as usize;
        len == sid_len(second) as usize
            && (0..len).all(|at| first.add(at).read() == second.add(at).read())
    }
}

unsafe fn has_member(token: u64, sid: *const u8) -> Result<bool, u32> {
    const IS_ENABLED: u64 = 4;
    const ONLY_DENIES: u64 = 0x10;
    unsafe {
        let user = Known::of(token, class::USER)?;
        let user = user.0.cast::<*const u8>().read();
        if is_same_sid(user, sid) {
            return Ok(true);
        }
        let groups = Known::of(token, class::GROUPS)?;
        let count = groups.0.cast::<u32>().read() as usize;
        let first = groups.0.cast::<[u64; 2]>().byte_add(size_of::<u64>());
        Ok((0..count).any(|index| {
            let [group, attributes] = first.add(index).read();
            attributes & (IS_ENABLED | ONLY_DENIES) == IS_ENABLED
                && is_same_sid(group as *const u8, sid)
        }))
    }
}

pub(super) unsafe extern "win64" fn has_member_of(
    token: u64,
    sid: *const u8,
    _flags: u32,
    to: *mut u8,
) -> u32 {
    unsafe {
        let found = if token == 0 {
            let token = effective(Thread::current(), process::current());
            let Some(token) = NonNull::new(token) else {
                to.write(0);
                return SUCCESS;
            };
            let found = has_member(foreign::handle(token), sid);
            object::dereference(token);
            found
        } else {
            has_member(token, sid)
        };
        to.write(matches!(found, Ok(true)).into());
        found.map_or_else(|status| status, |_| SUCCESS)
    }
}

pub(super) unsafe extern "win64" fn has_member_plainly(
    token: u64,
    sid: *const u8,
    to: *mut u8,
) -> u32 {
    unsafe { has_member_of(token, sid, 0, to) }
}

pub(super) unsafe extern "win64" fn attributes_of_token(
    _token: u64,
    _names: *const UnicodeString,
    count: u32,
    to: *mut [u64; 2],
    len: u32,
    needed: *mut u32,
) -> u32 {
    const VERSION: u64 = 1;
    const HEAD_LEN: u32 = 16;
    if count != 0 {
        return NOT_FOUND;
    }
    unsafe {
        if let Some(needed) = needed.as_mut() {
            *needed = HEAD_LEN;
        }
        if len < HEAD_LEN {
            return BUFFER_TOO_SMALL;
        }
        to.write([VERSION, 0]);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn duplicate(
    source: *mut Process,
    handle: u64,
    target: *mut Process,
    to: *mut u64,
    access: u32,
    attributes: u32,
    options: u32,
    _mode: u8,
) -> u32 {
    let close = |handle: u64| system::invoke(zw!("ZwClose"), &[handle]);
    let source = match unsafe { processes::open_process(source) } {
        Ok(source) => source,
        Err(status) => return status,
    };
    let opened = if target.is_null() {
        Ok(0)
    } else {
        unsafe { processes::open_process(target) }
    };
    let status = match opened {
        Ok(target) => {
            let status = system::invoke(
                zw!("ZwDuplicateObject"),
                &[
                    source,
                    handle,
                    target,
                    to as u64,
                    access.into(),
                    attributes.into(),
                    options.into(),
                ],
            );
            if target != 0 {
                close(target);
            }
            status
        }
        Err(status) => status,
    };
    close(source);
    status
}
