use core::mem::size_of;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicPtr, Ordering};

use rikka_nt_executive::Tag;

use super::{process as processes, system};
use crate::attributes::Attributes;
use crate::exports::zw;
use crate::object::{self};
use crate::process::{self, Process};
use crate::status::{
    BUFFER_TOO_SMALL, INFO_LENGTH_MISMATCH, INSUFFICIENT_RESOURCES, NOT_SUPPORTED, SUCCESS,
};
use crate::thread::Thread;
use crate::{foreign, memory};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Toke"));
const ACCESS_DENIED: u32 = 0xc000_0022;
const IMPERSONATION: u32 = 2;

mod class {
    pub(super) const SESSION_ID: u32 = 12;
    pub(super) const STATISTICS: u32 = 10;
    pub(super) const KIND: u32 = 8;
    pub(super) const LEVEL: u32 = 9;
    pub(super) const ELEVATION: u32 = 20;
    pub(super) const PRIVILEGES: u32 = 3;
}

unsafe fn read(token: NonNull<u8>, class: u32, to: *mut u8, len: u32) -> Result<u32, u32> {
    let mut needed = 0_u32;
    let status = system::invoke(
        zw!("ZwQueryInformationToken"),
        &[
            unsafe { foreign::handle(token) },
            class.into(),
            to as u64,
            len.into(),
            (&raw mut needed) as u64,
        ],
    );
    match status {
        SUCCESS => Ok(needed),
        INFO_LENGTH_MISMATCH | BUFFER_TOO_SMALL => Err(needed.max(1)),
        _ => Err(0),
    }
}

pub(super) unsafe extern "win64" fn query(token: NonNull<u8>, class: u32, to: *mut u64) -> u32 {
    unsafe {
        if matches!(
            class,
            class::SESSION_ID | class::KIND | class::LEVEL | class::ELEVATION
        ) {
            let read = read(token, class, to.cast(), size_of::<u32>() as u32);
            return read.map_or(NOT_SUPPORTED, |_| SUCCESS);
        }
        let Err(needed @ 1..) = read(token, class, ptr::null_mut(), 0) else {
            return NOT_SUPPORTED;
        };
        let Some(made) = memory::take(needed as usize, TAG) else {
            return INSUFFICIENT_RESOURCES;
        };
        if read(token, class, made.as_ptr(), needed).is_err() {
            memory::give_back(made);
            return NOT_SUPPORTED;
        }
        to.write(made.as_ptr() as u64);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn session(token: NonNull<u8>, to: *mut u32) -> u32 {
    let read = unsafe { read(token, class::SESSION_ID, to.cast(), 4) };
    read.map_or(NOT_SUPPORTED, |_| SUCCESS)
}

pub(super) unsafe extern "win64" fn authentication(token: NonNull<u8>, to: *mut u64) -> u32 {
    const LEN: usize = 56;
    const ID_AT: usize = 1;
    let mut statistics = [0_u64; LEN / 8];
    let place = statistics.as_mut_ptr().cast();
    match unsafe { read(token, class::STATISTICS, place, LEN as u32) } {
        Ok(_) => {
            unsafe { to.write(statistics[ID_AT]) };
            SUCCESS
        }
        Err(_) => NOT_SUPPORTED,
    }
}

unsafe fn number(token: NonNull<u8>, class: u32) -> u32 {
    let mut value = 0_u32;
    let place = (&raw mut value).cast();
    unsafe { read(token, class, place, 4) }.map_or(0, |_| value)
}

pub(super) unsafe extern "win64" fn kind(token: NonNull<u8>) -> u32 {
    unsafe { number(token, class::KIND) }
}

pub(super) unsafe extern "win64" fn level(token: NonNull<u8>) -> u32 {
    unsafe { number(token, class::LEVEL) }
}

pub(super) unsafe extern "win64" fn is_admin(token: NonNull<u8>) -> u8 {
    (unsafe { number(token, class::ELEVATION) } != 0).into()
}

pub(super) unsafe extern "win64" fn is_restricted(_token: NonNull<u8>) -> u8 {
    0
}

#[repr(C)]
pub(super) struct Subject {
    client: *mut u8,
    level: u32,
    primary: *mut u8,
    process: u64,
}

impl Subject {
    pub(super) unsafe fn token(this: *const Self) -> *mut u8 {
        unsafe {
            if (*this).client.is_null() {
                (*this).primary
            } else {
                (*this).client
            }
        }
    }
}

pub(super) unsafe fn effective(thread: *mut Thread, process: *mut Process) -> *mut u8 {
    let (mut copies, mut effective, mut level) = (0, 0, 0);
    let (copies, effective) = (&raw mut copies, &raw mut effective);
    unsafe {
        let own = processes::thread_token(thread, copies, effective, &raw mut level);
        if own.is_null() {
            processes::primary_token(process)
        } else {
            own
        }
    }
}

pub(super) unsafe extern "win64" fn capture_subject(to: *mut Subject) {
    unsafe { capture_subject_of(Thread::current(), process::current(), to) };
}

pub(super) unsafe extern "win64" fn capture_subject_of(
    thread: *mut Thread,
    process: *mut Process,
    to: *mut Subject,
) {
    unsafe {
        let client = if thread.is_null() {
            ptr::null_mut()
        } else {
            let (mut copies, mut effective, mut level) = (0, 0, 0);
            processes::thread_token(thread, &raw mut copies, &raw mut effective, &raw mut level)
        };
        to.write(Subject {
            client,
            level: IMPERSONATION,
            primary: processes::primary_token(process),
            process: Process::id(process),
        });
    }
}

pub(super) unsafe extern "win64" fn release_subject(subject: *mut Subject) {
    unsafe {
        for token in [(*subject).client, (*subject).primary] {
            if let Some(token) = NonNull::new(token) {
                object::dereference(token);
            }
        }
        (*subject).client = ptr::null_mut();
        (*subject).primary = ptr::null_mut();
    }
}

pub(super) unsafe extern "win64" fn forget_token(token: *mut u8) {
    if let Some(token) = NonNull::new(token) {
        unsafe { object::dereference(token) };
    }
}

pub(super) unsafe extern "win64" fn check_access_of(
    descriptor: *const u8,
    primary: *mut u8,
    client: *mut u8,
    wanted: u32,
    granted_before: u32,
    privileges: *mut *mut u8,
    mapping: *const u32,
    mode: u8,
    granted: *mut u32,
    status: *mut u32,
) -> u8 {
    let subject = Subject {
        client,
        level: IMPERSONATION,
        primary,
        process: 0,
    };
    unsafe {
        check_access(
            descriptor,
            &raw const subject,
            1,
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

pub(super) unsafe extern "win64" fn check_access(
    descriptor: *const u8,
    subject: *const Subject,
    _is_locked: u8,
    wanted: u32,
    granted_before: u32,
    _privileges: *mut *mut u8,
    mapping: *const u32,
    mode: u8,
    granted: *mut u32,
    status: *mut u32,
) -> u8 {
    const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
    const DUPLICATE_ACCESS: u64 = 0x000f_01ff;
    unsafe {
        let all = mapping.add(3).read();
        if mode == 0 {
            let whole = if wanted & MAXIMUM_ALLOWED != 0 {
                all
            } else {
                wanted
            };
            granted.write(whole | granted_before);
            status.write(SUCCESS);
            return 1;
        }
        let Some(token) = NonNull::new(Subject::token(subject)) else {
            status.write(ACCESS_DENIED);
            return 0;
        };
        let quality = [12_u32, 2, 1];
        let attributes = Attributes::NONE.with_quality(quality.as_ptr());
        let mut copy = 0_u64;
        let made = system::invoke(
            zw!("ZwDuplicateToken"),
            &[
                foreign::handle(token),
                DUPLICATE_ACCESS,
                attributes.address(),
                0,
                2,
                (&raw mut copy) as u64,
            ],
        );
        if made != SUCCESS {
            status.write(made);
            return 0;
        }
        let mut privileges = [0_u32; 32];
        let mut len = size_of_val(&privileges) as u32;
        let asked = system::invoke(
            zw!("ZwAccessCheck"),
            &[
                descriptor as u64,
                copy,
                wanted.into(),
                mapping as u64,
                privileges.as_mut_ptr() as u64,
                (&raw mut len) as u64,
                granted as u64,
                status as u64,
            ],
        );
        system::invoke(zw!("ZwClose"), &[copy]);
        if asked != SUCCESS {
            status.write(asked);
            return 0;
        }
        *granted |= granted_before;
        (status.read() == SUCCESS).into()
    }
}

#[repr(C)]
pub(super) struct PrivilegeSet {
    count: u32,
    control: u32,
    privileges: [[u32; 3]; 1],
}

pub(super) unsafe extern "win64" fn check_privileges(
    wanted: *mut PrivilegeSet,
    subject: *const Subject,
    mode: u8,
) -> u8 {
    const NEEDS_ALL: u32 = 1;
    const WAS_USED: u32 = 0x8000_0000;
    if mode == 0 {
        return 1;
    }
    unsafe {
        let Some(token) = NonNull::new(Subject::token(subject)) else {
            return 0;
        };
        let count = (*wanted).count as usize;
        let first = (&raw mut (*wanted).privileges).cast::<[u32; 3]>();
        let mut found = 0;
        for index in 0..count {
            let [low, high, attributes] = &mut *first.add(index);
            if holds(token, u64::from(*low) | u64::from(*high) << 32) {
                *attributes |= WAS_USED;
                found += 1;
            }
        }
        let needs_all = (*wanted).control & NEEDS_ALL != 0;
        (found == count || !needs_all && found != 0).into()
    }
}

pub(super) unsafe extern "win64" fn has_privilege(privilege: u64, mode: u8) -> u8 {
    if mode == 0 {
        return 1;
    }
    unsafe {
        let Some(token) = NonNull::new(processes::primary_token(process::current())) else {
            return 0;
        };
        let has = holds(token, privilege);
        object::dereference(token);
        has.into()
    }
}

unsafe fn holds(token: NonNull<u8>, privilege: u64) -> bool {
    const MOST: usize = 64;
    const IS_ENABLED: u32 = 2;
    unsafe {
        let mut list = [0_u32; 1 + MOST * 3];
        let len = size_of_val(&list) as u32;
        if read(token, class::PRIVILEGES, list.as_mut_ptr().cast(), len).is_err() {
            return false;
        }
        let count = (list[0] as usize).min(MOST);
        list[1..=count * 3].as_chunks::<3>().0.iter().any(|entry| {
            u64::from(entry[0]) | u64::from(entry[1]) << 32 == privilege
                && entry[2] & IS_ENABLED != 0
        })
    }
}

unsafe fn descriptor_of(object: NonNull<u8>) -> *mut u8 {
    unsafe {
        let place = AtomicPtr::from_ptr(object::security(object).cast::<*mut u8>());
        let known = place.load(Ordering::Acquire);
        let has_always = [&object::DEVICE, &object::DRIVER];
        if !known.is_null() || !has_always.iter().any(|kind| object::is(object, kind)) {
            return known;
        }
        let mut made = ptr::null_mut();
        let by_default = (&raw const super::security::BY_DEFAULT).cast();
        if super::security::capture(by_default, 0, 0, 1, &raw mut made) != SUCCESS {
            return ptr::null_mut();
        }
        let null = ptr::null_mut();
        match place.compare_exchange(null, made, Ordering::AcqRel, Ordering::Acquire) {
            Ok(_) => made,
            Err(known) => {
                super::pool::free(made);
                known
            }
        }
    }
}

pub(super) unsafe extern "win64" fn object_security(
    object: NonNull<u8>,
    descriptor: *mut *mut u8,
    is_allocated: *mut u8,
) -> u32 {
    unsafe {
        descriptor.write(descriptor_of(object));
        is_allocated.write(0);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn release_object_security(_descriptor: *mut u8, _made: u8) {}

pub(super) unsafe extern "win64" fn set_object_security(
    object: NonNull<u8>,
    _which: u32,
    descriptor: *const super::security::Descriptor,
) -> u32 {
    unsafe {
        let mut kept = ptr::null_mut();
        let status = super::security::capture(descriptor, 0, 0, 1, &raw mut kept);
        if status != SUCCESS {
            return status;
        }
        let place = object::security(object);
        let before = place.replace(kept as u64);
        if let Some(before) = NonNull::new(before as *mut u8) {
            memory::give_back(before);
        }
    }
    SUCCESS
}

pub(crate) unsafe fn may_open(object: NonNull<u8>, wanted: u32) -> Result<(), u32> {
    static FILE_RIGHTS: [u32; 4] = [0x0012_0089, 0x0012_0116, 0x0012_00a0, 0x001f_01ff];
    unsafe {
        let descriptor = descriptor_of(object).cast_const();
        let is_program = !Thread::is_of_system(Thread::current());
        if descriptor.is_null() || !is_program {
            return Ok(());
        }
        let mut subject = Subject {
            client: ptr::null_mut(),
            level: 0,
            primary: ptr::null_mut(),
            process: 0,
        };
        let (mut granted, mut status) = (0, ACCESS_DENIED);
        capture_subject(&raw mut subject);
        let may = check_access(
            descriptor,
            &raw const subject,
            0,
            wanted,
            0,
            ptr::null_mut(),
            FILE_RIGHTS.as_ptr(),
            1,
            &raw mut granted,
            &raw mut status,
        );
        release_subject(&raw mut subject);
        if may != 0 { Ok(()) } else { Err(status) }
    }
}
