use core::ptr::{self, NonNull};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{ObjectKind, Service};

use super::system;
use crate::attributes::{Attributes, attribute};
use crate::driver::{Driver, UnicodeString};
use crate::exports::zw;
use crate::object::{self, TYPE_MISMATCH, Type, TypeInfo};
use crate::process::{self, Process};
use crate::status::{
    ACCESS_VIOLATION, INSUFFICIENT_RESOURCES, INVALID_HANDLE, OBJECT_NAME_COLLISION,
    OBJECT_NAME_NOT_FOUND,
};
use crate::thread::{Client, Thread};
use crate::{exception, foreign, io, machine, memory, processor};

const THIS_PROCESS: u64 = u64::MAX;
const THIS_THREAD: u64 = u64::MAX - 1;
const IS_KERNEL_HANDLE: u32 = 0x200;
const NAME_TOO_LONG: u32 = 0xc000_0004;

#[repr(C)]
pub(super) struct ClientId {
    pub(super) process: u64,
    pub(super) thread: u64,
}

impl From<Client> for ClientId {
    fn from(Client { process, thread }: Client) -> Self {
        Self { process, thread }
    }
}

#[repr(transparent)]
pub(super) struct TypePointer(pub(super) &'static Type);

macro_rules! type_pointers {
    ($($name:ident = $kind:ident;)*) => {
        $(pub(super) static $name: TypePointer = TypePointer(&object::$kind);)*
    };
}

type_pointers! {
    THREAD_TYPE = THREAD;
    PROCESS_TYPE = PROCESS;
    DRIVER_TYPE = DRIVER;
    DEVICE_TYPE = DEVICE;
    FILE_TYPE = FILE;
    EVENT_TYPE = EVENT;
    SEMAPHORE_TYPE = SEMAPHORE;
    MUTANT_TYPE = MUTANT;
    TIMER_TYPE = TIMER;
    SECTION_TYPE = SECTION;
    KEY_TYPE = KEY;
    TOKEN_TYPE = TOKEN;
    JOB_TYPE = JOB;
    COMPLETION_TYPE = COMPLETION;
    WINDOW_STATION_TYPE = WINDOW_STATION;
    DESKTOP_TYPE = DESKTOP;
    COMPOSITION_TYPE = COMPOSITION;
    RAW_INPUT_TYPE = RAW_INPUT;
    CORE_MESSAGING_TYPE = CORE_MESSAGING;
    ACTIVATION_TYPE = ACTIVATION;
    ADAPTER_TYPE = ADAPTER;
    TRANSACTION_TYPE = TRANSACTION;
    PARTITION_TYPE = PARTITION;
}

unsafe fn itself(object: *mut u8) -> Result<(NonNull<u8>, u32), u32> {
    const ALL_ACCESS: u32 = 0x001f_ffff;
    let object = NonNull::new(object).ok_or(INVALID_HANDLE)?;
    unsafe { object::reference(object) };
    Ok((object, ALL_ACCESS))
}

unsafe fn find(handle: u64, access: u32) -> Result<(NonNull<u8>, u32), u32> {
    unsafe {
        match handle {
            THIS_THREAD => itself(Thread::current().cast()),
            THIS_PROCESS => itself(process::current().cast()),
            handle if object::is_own(handle) => object::find(handle, ptr::null()),
            handle => foreign::bring(handle, access),
        }
    }
}

pub(super) unsafe fn bring_of(handle: u64, kind: *const Type) -> Result<NonNull<u8>, u32> {
    let (object, _) = unsafe { find(handle, 0) }?;
    if !kind.is_null() && !ptr::eq(unsafe { object::type_of(object) }, kind) {
        unsafe { object::dereference(object) };
        return Err(TYPE_MISMATCH);
    }
    Ok(object)
}

pub(super) unsafe extern "win64" fn reference_by_handle(
    handle: u64,
    access: u32,
    kind: *const Type,
    mode: u8,
    to: *mut *mut u8,
    granted: *mut [u32; 2],
) -> u32 {
    let wanted = if mode == 0 { 0 } else { access };
    match unsafe { find(handle, wanted) } {
        Ok((object, access)) => unsafe {
            if !kind.is_null() && !object::is(object, &*kind) {
                object::dereference(object);
                to.write(ptr::null_mut());
                return TYPE_MISMATCH;
            }
            to.write(object.as_ptr());
            if let Some(granted) = granted.as_mut() {
                *granted = [0, access];
            }
            0
        },
        Err(status) => {
            unsafe { to.write(ptr::null_mut()) };
            status
        }
    }
}

pub(super) unsafe extern "win64" fn reference(object: NonNull<u8>) -> i64 {
    unsafe { object::reference(object) }
}

pub(super) unsafe extern "win64" fn dereference(object: NonNull<u8>) -> i64 {
    unsafe { object::dereference(object) }
}

pub(super) unsafe extern "win64" fn current_thread_id() -> u64 {
    unsafe { (*processor::current_thread()).client.thread }
}

pub(super) unsafe extern "win64" fn current_process_id() -> u64 {
    unsafe { (*processor::current_thread()).client.process }
}

pub(super) unsafe extern "win64" fn current_process() -> *mut Process {
    process::current()
}

pub(super) unsafe extern "win64" fn process_of_thread(thread: *mut Thread) -> *mut Process {
    unsafe { (*thread).process }
}

unsafe fn handle_outside(object: NonNull<u8>, owner: u64, access: u32) -> Option<Result<u64, u32>> {
    const ALL_ACCESS: u32 = 0x001f_ffff;
    let access = if access == 0 { ALL_ACCESS } else { access };
    let ask = |kind: ObjectKind, id: u64| {
        let arguments = [owner, kind as u64, id, access.into()];
        machine::serve(Service::HandToProcess, arguments)
    };
    unsafe {
        if object::is(object, &object::PROCESS) {
            let process = object.cast::<Process>().as_ptr();
            let is_system = ptr::eq(process, process::system());
            return (!is_system).then(|| ask(ObjectKind::Process, Process::id(process)));
        }
        if object::is(object, &object::THREAD) {
            let thread = object.cast::<Thread>().as_ptr();
            let is_system = Thread::is_of_system(thread);
            return (!is_system).then(|| ask(ObjectKind::Thread, (*thread).client.thread));
        }
        if object::is(object, &object::FILE) {
            let handle = io::FileObject::handle(object.cast().as_ptr());
            return Some(match handle {
                Some(handle) => ask(ObjectKind::Other, handle),
                None if owner == 0 => return None,
                None => ask(ObjectKind::DriverFile, object.as_ptr() as u64),
            });
        }
        let is_foreign = foreign::is(object);
        is_foreign.then(|| ask(ObjectKind::Other, foreign::handle(object)))
    }
}

unsafe fn hand_out(object: NonNull<u8>, attributes: u32, access: u32) -> Result<u64, u32> {
    let is_for_kernel =
        attributes & IS_KERNEL_HANDLE != 0 || ptr::eq(process::current(), process::system());
    let owner = if is_for_kernel {
        0
    } else {
        unsafe { Process::id(process::current()) }
    };
    match unsafe { handle_outside(object, owner, access) } {
        Some(handle) => handle,
        None => unsafe { object::open(object, access) }.ok_or(INSUFFICIENT_RESOURCES),
    }
}

pub(super) unsafe extern "win64" fn open_by_pointer(
    object: NonNull<u8>,
    attributes: u32,
    _state: *const u8,
    access: u32,
    kind: *const Type,
    mode: u8,
    to: *mut u64,
) -> u32 {
    if !kind.is_null() && mode != 0 && !unsafe { object::is(object, &*kind) } {
        return TYPE_MISMATCH;
    }
    match unsafe { hand_out(object, attributes, access) } {
        Ok(handle) => {
            unsafe { to.write(handle) };
            0
        }
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn reference_by_pointer(
    object: NonNull<u8>,
    _access: u32,
    kind: *const Type,
    mode: u8,
) -> u32 {
    if !kind.is_null() && mode != 0 && !unsafe { object::is(object, &*kind) } {
        return TYPE_MISMATCH;
    }
    unsafe { object::reference(object) };
    0
}

pub(super) unsafe extern "win64" fn type_of(object: NonNull<u8>) -> *const Type {
    unsafe { object::type_of(object) }
}

pub(super) unsafe extern "win64" fn is_kernel_handle(handle: u64) -> u8 {
    const FIRST: u64 = 0xffff_ffff_8000_0000;
    (FIRST..THIS_THREAD).contains(&handle).into()
}

#[repr(C)]
struct NameInformation {
    name: UnicodeString,
}

unsafe fn name_of(object: NonNull<u8>) -> [UnicodeString; 2] {
    const NONE: UnicodeString = UnicodeString::EMPTY;
    unsafe {
        if object::is(object, &object::DRIVER) {
            [Driver::name(object.cast().as_ptr()), NONE]
        } else if object::is(object, &object::DEVICE) {
            [io::name_of(object.cast().as_ptr()), NONE]
        } else if object::is(object, &object::FILE) {
            let file = object.cast::<io::FileObject>().as_ptr();
            let device = (*file).device;
            let volume = io::volume_of(device).map(|volume| {
                let name = io::Volume::name(volume);
                let len = size_of_val(name) as u16;
                UnicodeString {
                    len,
                    room: len,
                    letters: name.as_ptr().cast_mut(),
                }
            });
            let volume = volume.unwrap_or_else(|| io::name_of(device));
            [volume, io::FileObject::name(file)]
        } else if foreign::is(object) {
            [foreign::name(object), NONE]
        } else {
            [NONE, NONE]
        }
    }
}

pub(super) unsafe extern "win64" fn query_name(
    object: NonNull<u8>,
    to: *mut u8,
    room: u32,
    needed: *mut u32,
) -> u32 {
    unsafe {
        let names = name_of(object);
        let len: usize = names.iter().map(|name| usize::from(name.len)).sum();
        let head = size_of::<NameInformation>();
        let whole = if len == 0 { head } else { head + len + 2 };
        needed.write(whole as u32);
        if (room as usize) < whole {
            return NAME_TOO_LONG;
        }
        let letters = to.add(head).cast::<u16>();
        let mut done = 0;
        for name in names {
            let count = usize::from(name.len / 2);
            if count != 0 {
                ptr::copy_nonoverlapping(name.letters, letters.add(done), count);
            }
            done += count;
        }
        let is_named = done != 0;
        if is_named {
            letters.add(done).write(0);
        }
        to.cast::<NameInformation>().write(NameInformation {
            name: UnicodeString {
                len: len as u16,
                room: if is_named { len as u16 + 2 } else { 0 },
                letters: if is_named { letters } else { ptr::null_mut() },
            },
        });
    }
    0
}

struct Captured(UnicodeString);

impl Captured {
    unsafe fn of(name: *const UnicodeString) -> Result<Self, u32> {
        const TAG: Tag = Tag(u32::from_le_bytes(*b"ObNm"));
        let mut text = UnicodeString::EMPTY;
        let place = (&raw mut text).cast();
        unsafe {
            if !exception::copy_safely(place, name.cast(), size_of::<UnicodeString>()) {
                return Err(ACCESS_VIOLATION);
            }
            let len = usize::from(text.len);
            let made = memory::take(len + 2, TAG).ok_or(INSUFFICIENT_RESOURCES)?;
            if !exception::copy_safely(made.as_ptr(), text.letters.cast(), len) {
                memory::give_back(made);
                return Err(ACCESS_VIOLATION);
            }
            text.letters = made.cast().as_ptr();
        }
        Ok(Self(text))
    }
}

impl Drop for Captured {
    fn drop(&mut self) {
        if let Some(letters) = NonNull::new(self.0.letters) {
            unsafe { memory::give_back(letters.cast()) };
        }
    }
}

pub(super) unsafe extern "win64" fn reference_by_name(
    name: *const UnicodeString,
    _attributes: u32,
    _state: *const u8,
    access: u32,
    kind: *const Type,
    _mode: u8,
    _context: *const u8,
    to: *mut *mut u8,
) -> u32 {
    unsafe {
        let captured = match Captured::of(name) {
            Ok(captured) => captured,
            Err(status) => return status,
        };
        let wanted = &captured.0;
        let name = &raw const *wanted;
        let is_it = |known: &UnicodeString| super::text::equals_unicode(known, wanted, 1) != 0;
        if ptr::eq(kind, &object::DRIVER) {
            let found = crate::driver::find(is_it);
            to.write(found.map_or(ptr::null_mut(), |found| found.cast().as_ptr()));
            return if found.is_some() {
                0
            } else {
                OBJECT_NAME_NOT_FOUND
            };
        }
        if ptr::eq(kind, &object::DEVICE) {
            return match io::find_named(name) {
                Ok(device) => {
                    object::reference(NonNull::new_unchecked(device.cast()));
                    to.write(device.cast());
                    0
                }
                Err(status) => status,
            };
        }
        if let Some(found) = object::find_name(is_it) {
            if !kind.is_null() && !object::is(found, &*kind) {
                object::dereference(found);
                return TYPE_MISMATCH;
            }
            to.write(found.as_ptr());
            return 0;
        }
        let service = if ptr::eq(kind, &object::EVENT) {
            zw!("ZwOpenEvent")
        } else if ptr::eq(kind, &object::SECTION) {
            zw!("ZwOpenSection")
        } else if ptr::eq(kind, &object::KEY) {
            zw!("ZwOpenKey")
        } else {
            return OBJECT_NAME_NOT_FOUND;
        };
        let named = Attributes::named(name, attribute::IGNORES_CASE);
        let mut handle = 0_u64;
        let given = [(&raw mut handle) as u64, access.into(), named.address()];
        let status = system::invoke(service, &given);
        if status != 0 {
            return status;
        }
        let found = bring_of(handle, kind);
        system::invoke(zw!("ZwClose"), &[handle]);
        match found {
            Ok(found) => {
                to.write(found.as_ptr());
                0
            }
            Err(status) => status,
        }
    }
}

pub(super) unsafe extern "win64" fn open_by_name(
    attributes: *const Attributes,
    kind: *const Type,
    mode: u8,
    state: *const u8,
    access: u32,
    context: *const u8,
    to: *mut u64,
) -> u32 {
    let mut given = Attributes::NONE;
    let mut found = ptr::null_mut();
    unsafe {
        let place = (&raw mut given).cast();
        if !exception::copy_safely(place, attributes.cast(), size_of::<Attributes>()) {
            return ACCESS_VIOLATION;
        }
        let (name, flags) = (given.name, given.flags);
        let status = reference_by_name(
            name,
            flags,
            state,
            access,
            kind,
            mode,
            context,
            &raw mut found,
        );
        let Some(found) = NonNull::new(found).filter(|_| status == 0) else {
            return status;
        };
        let handed = hand_out(found, flags, access);
        object::dereference(found);
        match handed {
            Ok(handle) => {
                to.write(handle);
                0
            }
            Err(status) => status,
        }
    }
}

pub(super) unsafe extern "win64" fn create_type(
    name: *const UnicodeString,
    info: *const TypeInfo,
    _security: *const u8,
    to: *mut *const Type,
) -> u32 {
    let Some(made) = (unsafe { object::create_type(&*name, &*info) }) else {
        return INSUFFICIENT_RESOURCES;
    };
    unsafe { to.write(made.as_ptr()) };
    0
}

pub(super) unsafe extern "win64" fn create_object(
    _probe: u8,
    kind: *const Type,
    attributes: *const Attributes,
    _mode: u8,
    _context: *const u8,
    len: u32,
    _paged: u32,
    _nonpaged: u32,
    to: *mut *mut u8,
) -> u32 {
    let Some(made) = object::create(unsafe { &*kind }, len as usize) else {
        return INSUFFICIENT_RESOURCES;
    };
    unsafe {
        if let Some(attributes) = attributes.as_ref() {
            object::wanted_name(made).write(attributes.name as u64);
            if !attributes.security.is_null() {
                super::tokens::set_object_security(made, 0, attributes.security);
            }
        }
        to.write(made.as_ptr());
    }
    0
}

pub(super) unsafe extern "win64" fn insert_object(
    object: NonNull<u8>,
    _state: *const u8,
    access: u32,
    bias: u32,
    same: *mut *mut u8,
    to: *mut u64,
) -> u32 {
    unsafe {
        if let Some(same) = same.as_mut() {
            *same = object.as_ptr();
        }
        for _ in 0..bias {
            object::reference(object);
        }
        let name = object::wanted_name(object).replace(0) as *const UnicodeString;
        if let Some(name) = name.as_ref().filter(|name| name.len != 0) {
            let is_it = |known: &UnicodeString| super::text::equals_unicode(known, name, 1) != 0;
            if let Some(other) = object::find_name(is_it) {
                object::dereference(other);
                object::dereference(object);
                return OBJECT_NAME_COLLISION;
            }
            if !object::enter_name(object, name) {
                return INSUFFICIENT_RESOURCES;
            }
        }
        let Some(to) = to.as_mut() else {
            return 0;
        };
        let handle = object::open(object, access);
        object::dereference(object);
        let Some(handle) = handle else {
            return INSUFFICIENT_RESOURCES;
        };
        *to = handle;
    }
    0
}

pub(super) unsafe extern "win64" fn close(handle: u64, _mode: i8) -> u32 {
    system::invoke(zw!("ZwClose"), &[handle])
}

pub(super) unsafe extern "win64" fn kept(object: NonNull<u8>) -> u8 {
    unsafe { object::reference_if_kept(object) }.into()
}

pub(super) unsafe extern "win64" fn reference_tagged(object: NonNull<u8>, _tag: u32) -> i64 {
    unsafe { object::reference(object) }
}

pub(super) unsafe extern "win64" fn dereference_tagged(object: NonNull<u8>, _tag: u32) -> i64 {
    unsafe { object::dereference(object) }
}

pub(super) unsafe extern "win64" fn reference_by_handle_tagged(
    handle: u64,
    access: u32,
    kind: *const Type,
    mode: u8,
    _tag: u32,
    to: *mut *mut u8,
    granted: *mut [u32; 2],
) -> u32 {
    unsafe { reference_by_handle(handle, access, kind, mode, to, granted) }
}
