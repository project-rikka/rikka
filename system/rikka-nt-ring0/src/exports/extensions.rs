use core::mem::transmute;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicPtr, Ordering};

use super::framework;
use super::text::AnsiString;
use crate::driver::UnicodeString;
use crate::memory;
use crate::status::NOT_IMPLEMENTED;

mod authority {
    pub(super) const ID: u16 = 2;
    pub(super) const VERSION: u16 = 1;
    pub(super) const DEREGISTER: usize = 1;
    pub(super) const FREE: usize = 2;
    pub(super) const LOG_ON: usize = 3;
    pub(super) const LOOK_UP: usize = 4;
    pub(super) const REGISTER: usize = 5;
    pub(super) const COUNT: u16 = 6;
}

static AUTHORITY: AtomicPtr<u64> = AtomicPtr::new(ptr::null_mut());

#[repr(C)]
pub(super) struct Registration {
    id: u16,
    version: u16,
    reserved: u16,
    count: u16,
    functions: *mut u64,
    host: *mut *const u64,
    driver: *mut u8,
}

pub(super) unsafe extern "win64" fn register(
    to: *mut *mut u8,
    _version: u32,
    given: *const Registration,
) -> u32 {
    unsafe {
        let Registration {
            id,
            version,
            count,
            functions,
            ..
        } = given.read();
        if (id, version) == (authority::ID, authority::VERSION) && count >= authority::COUNT {
            AUTHORITY.store(functions, Ordering::Release);
        }
        framework::keep_counters(to, functions as u64)
    }
}

pub(super) unsafe extern "win64" fn unregister(extension: *mut *mut u64) {
    let Some(extension) = NonNull::new(extension) else {
        return;
    };
    unsafe {
        let gone = extension.read();
        let null = ptr::null_mut();
        let _ = AUTHORITY.compare_exchange(gone, null, Ordering::AcqRel, Ordering::Acquire);
        memory::give_back(extension.cast());
    }
}

fn function(index: usize) -> Option<u64> {
    let functions = AUTHORITY.load(Ordering::Acquire);
    let function = (!functions.is_null()).then(|| unsafe { functions.add(index).read() });
    function.filter(|&function| function != 0)
}

pub(super) unsafe extern "win64" fn register_logon_process(
    name: *const AnsiString,
    handle: *mut u64,
    mode: *mut u32,
) -> u32 {
    type Register = unsafe extern "win64" fn(*const AnsiString, *mut u64, *mut u32) -> u32;
    function(authority::REGISTER).map_or(NOT_IMPLEMENTED, |function| unsafe {
        transmute::<u64, Register>(function)(name, handle, mode)
    })
}

pub(super) unsafe extern "win64" fn deregister_logon_process(handle: u64) -> u32 {
    type Deregister = unsafe extern "win64" fn(u64) -> u32;
    function(authority::DEREGISTER).map_or(NOT_IMPLEMENTED, |function| unsafe {
        transmute::<u64, Deregister>(function)(handle)
    })
}

pub(super) unsafe extern "win64" fn look_up_package(
    handle: u64,
    name: *const AnsiString,
    package: *mut u32,
) -> u32 {
    type LookUp = unsafe extern "win64" fn(u64, *const AnsiString, *mut u32) -> u32;
    function(authority::LOOK_UP).map_or(NOT_IMPLEMENTED, |function| unsafe {
        transmute::<u64, LookUp>(function)(handle, name, package)
    })
}

pub(super) unsafe extern "win64" fn free_return_buffer(buffer: *mut u8) -> u32 {
    type Free = unsafe extern "win64" fn(*mut u8) -> u32;
    function(authority::FREE).map_or(NOT_IMPLEMENTED, |function| unsafe {
        transmute::<u64, Free>(function)(buffer)
    })
}

type LogOn = unsafe extern "win64" fn(
    u64,
    *const AnsiString,
    u32,
    u32,
    *const u8,
    u32,
    *const u8,
    *const u8,
    *mut *mut u8,
    *mut u32,
    *mut u64,
    *mut u64,
    *mut UnicodeString,
    *mut u32,
) -> u32;

pub(super) unsafe extern "win64" fn log_on(
    handle: u64,
    origin: *const AnsiString,
    kind: u32,
    package: u32,
    information: *const u8,
    len: u32,
    groups: *const u8,
    source: *const u8,
    profile: *mut *mut u8,
    profile_len: *mut u32,
    id: *mut u64,
    token: *mut u64,
    quotas: *mut UnicodeString,
    reason: *mut u32,
) -> u32 {
    function(authority::LOG_ON).map_or(NOT_IMPLEMENTED, |function| unsafe {
        transmute::<u64, LogOn>(function)(
            handle,
            origin,
            kind,
            package,
            information,
            len,
            groups,
            source,
            profile,
            profile_len,
            id,
            token,
            quotas,
            reason,
        )
    })
}
