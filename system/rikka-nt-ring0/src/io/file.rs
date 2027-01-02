use core::mem::{offset_of, size_of};
use core::ptr::NonNull;

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::Opening;

use super::device::{Device, copy_letters, highest};
use super::request::{self, Irp, Location, operation};
use super::volume::Volume;
use super::{NO_SUCH_DEVICE, is_error};
use crate::dispatcher::{Header, kind};
use crate::driver::UnicodeString;
use crate::exports::zw;
use crate::list::ListEntry;
use crate::status::{INSUFFICIENT_RESOURCES, INVALID_PARAMETER};
use crate::text::{Text, letters_of};
use crate::{exports, memory, object};

const KIND: i16 = 5;
const TAG: Tag = Tag(u32::from_le_bytes(*b"File"));

const IS_SYNCHRONOUS: u32 = 2;
const IS_OPENED: u32 = 0x4_0000;
const IS_CLEANED_UP: u32 = 0x4000;

const STREAM_KIND: i16 = 0x0705;
const ADVANCED_HEADER: u8 = 0x40;
const SUPPORTS_CONTEXTS: u8 = 2;

const READS: u32 = 1;
const WRITES: u32 = 2 | 4;
const DELETES: u32 = 0x1_0000;

#[repr(C)]
pub(crate) struct FileObject {
    kind: i16,
    len: i16,
    pub(crate) device: *mut Device,
    volume: *mut Volume,
    contexts: [u64; 2],
    section: u64,
    cache: u64,
    final_status: u32,
    related: *mut FileObject,
    locks: u8,
    is_deleted: u8,
    accesses: [u8; 6],
    flags: u32,
    name: UnicodeString,
    position: i64,
    waiters: u32,
    busy: u32,
    last_lock: u64,
    lock: [u64; 3],
    event: [u64; 3],
    completion: u64,
    line_lock: u64,
    pub(super) requests: ListEntry,
    extension: u64,
}

const _: () = {
    assert!(size_of::<FileObject>() == 0xd8);
    assert!(offset_of!(FileObject, flags) == 0x50);
    assert!(offset_of!(FileObject, name) == 0x58);
    assert!(offset_of!(FileObject, lock) == 0x80);
    assert!(offset_of!(FileObject, requests) == 0xc0);
};

#[repr(C)]
struct Whole {
    file: FileObject,
    handle: u64,
    contexts: ListEntry,
    stream: StreamHeader,
    sections: [u64; 3],
}

#[repr(C)]
struct StreamHeader {
    kind: i16,
    len: i16,
    flags: [u8; 4],
    resources: [u64; 2],
    sizes: [u64; 3],
    mutex: u64,
    contexts: ListEntry,
    lock: u64,
    file_contexts: u64,
    more: [u64; 4],
}

impl FileObject {
    pub(crate) unsafe fn contexts(this: *mut Self) -> *mut ListEntry {
        unsafe { &raw mut (*this.cast::<Whole>()).contexts }
    }

    pub(crate) unsafe fn handle(this: *mut Self) -> Option<u64> {
        let handle = unsafe { (*this.cast::<Whole>()).handle };
        (handle != 0).then_some(handle)
    }

    pub(super) unsafe fn open_handle(this: *mut Self) -> Result<u64, u32> {
        unsafe {
            if let Some(handle) = Self::handle(this) {
                return Ok(handle);
            }
            let volume = super::volume::of_device((*this).device).ok_or(INVALID_PARAMETER)?;
            let parts = [Volume::name(volume), letters_of(&raw const (*this).name)];
            let path = Text::joined(&parts).ok_or(INSUFFICIENT_RESOURCES)?;
            let handle = super::volume::open_path(path.as_unicode())?;
            (*this.cast::<Whole>()).handle = handle;
            Ok(handle)
        }
    }

    pub(super) unsafe fn is_synchronous(this: *const Self) -> bool {
        unsafe { (*this).flags & IS_SYNCHRONOUS != 0 }
    }

    pub(crate) unsafe fn name(this: *const Self) -> UnicodeString {
        unsafe { (*this).name }
    }

    pub(crate) unsafe fn stand_in(
        device: *mut Device,
        volume: *mut Volume,
        path: &[u16],
        handle: u64,
        access: u32,
    ) -> Option<NonNull<Self>> {
        const SHARES_ALL: u64 = 7;
        let opening = Opening {
            device: device as u64,
            name: [path.as_ptr() as u64, path.len() as u64 * 2],
            access: access.into(),
            sharing: SHARES_ALL,
            is_synchronous: 1,
            ..Opening::default()
        };
        unsafe {
            let made = new(device, &opening)?;
            (*made.as_ptr()).volume = volume;
            let whole = made.cast::<Whole>().as_ptr();
            (*whole).handle = handle;
            let stream = &raw mut (*whole).stream;
            (*stream).kind = STREAM_KIND;
            (*stream).len = size_of::<StreamHeader>() as i16;
            (*stream).flags = [ADVANCED_HEADER, 0, SUPPORTS_CONTEXTS, 0];
            ListEntry::begin(&raw mut (*stream).contexts);
            (*whole).file.contexts = [stream as u64, stream as u64];
            (*whole).file.section = (&raw mut (*whole).sections) as u64;
            Some(made)
        }
    }
}

unsafe fn new(device: *mut Device, opening: &Opening) -> Option<NonNull<FileObject>> {
    let made = object::create(&object::FILE, size_of::<Whole>())?.cast::<FileObject>();
    let [name, name_len] = opening.name;
    unsafe {
        let Some(letters) = memory::take(name_len as usize + 2, TAG) else {
            object::dereference(made.cast());
            return None;
        };
        let letters = letters.cast::<u16>().as_ptr();
        copy_letters(name, name_len, letters);
        let file = made.as_ptr();
        (*file).kind = KIND;
        (*file).len = size_of::<FileObject>() as i16;
        (*file).device = device;
        (*file).name = UnicodeString {
            len: name_len as u16,
            room: name_len as u16 + 2,
            letters,
        };
        let access = opening.access as u32;
        let sharing = opening.sharing as u32;
        (*file).accesses = [
            access & READS != 0,
            access & WRITES != 0,
            access & DELETES != 0,
            sharing & 1 != 0,
            sharing & 2 != 0,
            sharing & 4 != 0,
        ]
        .map(u8::from);
        if opening.is_synchronous != 0 {
            (*file).flags = IS_SYNCHRONOUS;
        }
        ListEntry::begin(&raw mut (*file).requests);
        ListEntry::begin(FileObject::contexts(file));
        let lock = (&raw mut (*file).lock).cast::<Header>();
        Header::begin(lock, kind::SYNCHRONIZATION_EVENT, 1);
        let event = (&raw mut (*file).event).cast::<Header>();
        Header::begin(event, kind::NOTIFICATION_EVENT, 0);
        Device::reference(device, 1);
    }
    Some(made)
}

pub(crate) unsafe fn forget_file(file: NonNull<u8>) {
    unsafe {
        let file = file.cast::<FileObject>().as_ptr();
        if let Some(letters) = NonNull::new((*file).name.letters) {
            memory::give_back(letters.cast());
        }
        if (*file).flags & IS_OPENED != 0 {
            let _ = send(file, operation::CLOSE, |_, _| {});
        }
        if let Some(handle) = FileObject::handle(file) {
            exports::invoke(zw!("ZwClose"), &[handle]);
        }
        Device::reference((*file).device, -1);
    }
}

impl FileObject {
    pub(super) unsafe fn send_to(
        this: *mut Self,
        device: *mut Device,
        major: u8,
        parameters: [u64; 4],
    ) -> Result<u64, u32> {
        unsafe {
            let device = highest(device);
            let irp = request::allocate((*device).stack_len).ok_or(INSUFFICIENT_RESOURCES)?;
            let location = request::set_up(irp, major, this);
            (*location).parameters = parameters;
            request::send_and_wait(device, irp)
        }
    }
}

unsafe fn send(
    file: *mut FileObject,
    major: u8,
    fill: impl FnOnce(*mut Irp, *mut Location),
) -> Result<u64, u32> {
    unsafe {
        let device = highest((*file).device);
        let irp = request::allocate((*device).stack_len).ok_or(INSUFFICIENT_RESOURCES)?;
        let location = request::set_up(irp, major, file);
        fill(irp, location);
        request::send_and_wait(device, irp)
    }
}

pub(crate) unsafe fn open(opening: &Opening) -> Result<u64, u32> {
    const CREATE_OPTIONS_AT: usize = 1;
    const SHARING_AT: usize = 2;
    const ATTRIBUTES_LEN_AT: usize = 3;
    unsafe {
        let device = opening.device as *mut Device;
        let named = NonNull::new(device.cast()).ok_or(INSUFFICIENT_RESOURCES)?;
        if Device::is_initializing(device) {
            return Err(NO_SUCH_DEVICE);
        }
        let [attributes, attributes_len] = opening.attributes;
        let (access, options) = (opening.access as u32, opening.options as u32);
        exports::with_context(Some(named), access, options, |context| {
            let file = new(device, opening).ok_or(INSUFFICIENT_RESOURCES)?;
            let sent = send(file.as_ptr(), operation::CREATE, |irp, location| {
                if attributes_len != 0 {
                    (*irp).buffer = attributes;
                    (*location).parameters[ATTRIBUTES_LEN_AT] = attributes_len;
                }
                (*location).parameters[0] = context;
                (*location).parameters[CREATE_OPTIONS_AT] = opening.options;
                (*location).parameters[SHARING_AT] = opening.sharing << 16;
            });
            match sent {
                Err(status) if is_error(status) => {
                    object::dereference(file.cast());
                    Err(status)
                }
                _ => {
                    (*file.as_ptr()).flags |= IS_OPENED;
                    Ok(file.as_ptr() as u64)
                }
            }
        })
    }
}

pub(crate) unsafe fn open_own(device: *mut Device) -> Result<*mut FileObject, u32> {
    const EXISTING: u64 = 1 << 24;
    let opening = Opening {
        device: device as u64,
        access: u64::from(READS | WRITES),
        sharing: 7,
        options: EXISTING,
        is_synchronous: 1,
        ..Opening::default()
    };
    unsafe {
        let file = open(&opening)? as *mut FileObject;
        clean_up(file);
        Ok(file)
    }
}

unsafe fn clean_up(file: *mut FileObject) {
    unsafe {
        let _ = send(file, operation::CLEANUP, |_, _| {});
        (*file).flags |= IS_CLEANED_UP;
    }
}

pub(crate) unsafe fn close(file: *mut FileObject) {
    unsafe {
        request::cancel_all_of(file);
        clean_up(file);
        object::dereference(NonNull::new_unchecked(file.cast()));
    }
}

pub(super) unsafe fn note_status(file: *mut FileObject, status: u32) {
    if let Some(file) = unsafe { file.as_mut() } {
        file.final_status = status;
    }
}
