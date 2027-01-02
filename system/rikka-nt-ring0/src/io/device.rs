use core::mem::{offset_of, size_of};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::Service;

use super::NO_SUCH_DEVICE;
use super::request::Irp;
use super::volume::Volume;
use crate::dispatcher::{Header, kind};
use crate::driver::{Driver, UnicodeString};
use crate::level::Spin;
use crate::list;
use crate::list::ListEntry;
use crate::status::{INSUFFICIENT_RESOURCES, INVALID_PARAMETER};
use crate::text::{Text, hexadecimal};
use crate::{exports, machine, memory, object};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Devi"));
const KIND: i16 = 3;
const EXTENSION_KIND: i16 = 13;
const QUEUE_KIND: i16 = 0x14;
const IS_INITIALIZING: u32 = 0x80;
const HAS_NAME: u32 = 0x40;
const IS_EXCLUSIVE: u32 = 8;
pub(crate) const NAMES_ITSELF: u32 = 0x80;
const SECTOR_LEN: u16 = 0x200;
const MOST_NAME: usize = 256;

#[repr(C)]
struct Extension {
    kind: i16,
    len: u16,
    device: *mut Device,
    power_flags: u32,
    power: u64,
    flags: u32,
    node: u64,
    attached_to: *mut Device,
    more: [u64; 7],
}

#[repr(C)]
pub(crate) struct Device {
    kind: i16,
    len: u16,
    references: i32,
    driver: *mut Driver,
    next: *mut Device,
    attached: *mut Device,
    current: u64,
    timer: u64,
    pub(crate) flags: u32,
    characteristics: u32,
    pub(super) volume: *mut Volume,
    own: *mut u8,
    device_type: u32,
    pub(crate) stack_len: i8,
    wait: [u64; 9],
    alignment: u32,
    queue: [u64; 5],
    call: [u64; 8],
    active_threads: u32,
    security: u64,
    lock: [u64; 3],
    sector_len: u16,
    spare: u16,
    extension: *mut Extension,
    reserved: [u64; 2],
}

const _: () = {
    assert!(size_of::<Extension>() == 0x70);
    assert!(offset_of!(Extension, attached_to) == 0x30);
    assert!(size_of::<Device>() == 0x150);
    assert!(offset_of!(Device, stack_len) == 0x4c);
    assert!(offset_of!(Device, alignment) == 0x98);
    assert!(offset_of!(Device, queue) == 0xa0);
    assert!(offset_of!(Device, call) == 0xc8);
    assert!(offset_of!(Device, lock) == 0x118);
    assert!(offset_of!(Device, extension) == 0x138);
};

#[repr(C)]
struct Whole {
    device: Device,
    extension: Extension,
    name: UnicodeString,
}

static STACKS: Spin<()> = Spin::new(());

impl Device {
    pub(crate) unsafe fn driver(this: *mut Self) -> *mut Driver {
        unsafe { (*this).driver }
    }

    pub(crate) unsafe fn end_initializing(driver: *mut Driver) {
        let _stacks = STACKS.lock();
        unsafe {
            let mut device = Driver::devices(driver).read();
            while !device.is_null() {
                (*device).flags &= !IS_INITIALIZING;
                device = (*device).next;
            }
        }
    }

    pub(super) unsafe fn is_initializing(this: *mut Self) -> bool {
        unsafe { (*this).flags & IS_INITIALIZING != 0 }
    }

    pub(crate) unsafe fn any_is_used(driver: *mut Driver) -> bool {
        let _stacks = STACKS.lock();
        unsafe {
            let mut device = Driver::devices(driver).read();
            while !device.is_null() {
                if (*device).references != 0 {
                    return true;
                }
                device = (*device).next;
            }
        }
        false
    }

    pub(crate) unsafe fn reference(this: *mut Self, count: i32) {
        let _stacks = STACKS.lock();
        unsafe { (*this).references += count };
    }
}

unsafe fn letters(text: *const UnicodeString) -> Option<(u64, u64)> {
    let text = unsafe { text.as_ref() }?;
    let is_known = text.len != 0 && usize::from(text.len) <= MOST_NAME * 2;
    is_known.then_some((text.letters as u64, text.len.into()))
}

fn new_name() -> Option<Text> {
    const ROOM: usize = 16;
    static NEXT_NUMBER: AtomicU32 = AtomicU32::new(1);
    let number = NEXT_NUMBER.fetch_add(1, Ordering::Relaxed);
    let mut name = Text::new(ROOM)?;
    name.add_plain("\\Device\\");
    name.add(&hexadecimal::<8>(number.into()));
    Some(name)
}

pub(crate) unsafe fn create(
    driver: *mut Driver,
    own_len: u32,
    name: *const UnicodeString,
    device_type: u32,
    characteristics: u32,
    is_exclusive: bool,
) -> Result<*mut Device, u32> {
    let own_at = size_of::<Whole>().next_multiple_of(16);
    let made =
        object::create(&object::DEVICE, own_at + own_len as usize).ok_or(INSUFFICIENT_RESOURCES)?;
    let whole = made.cast::<Whole>().as_ptr();
    unsafe {
        let device = &raw mut (*whole).device;
        let extension = &raw mut (*whole).extension;
        (*extension).kind = EXTENSION_KIND;
        (*extension).device = device;
        (*device).kind = KIND;
        (*device).len = (size_of::<Device>() + own_len as usize) as u16;
        (*device).driver = driver;
        (*device).flags = IS_INITIALIZING;
        (*device).characteristics = characteristics;
        (*device).device_type = device_type;
        (*device).stack_len = 1;
        (*device).sector_len = SECTOR_LEN;
        (*device).extension = extension;
        if own_len != 0 {
            (*device).own = made.as_ptr().add(own_at);
        }
        if is_exclusive {
            (*device).flags |= IS_EXCLUSIVE;
        }
        let queue = (&raw mut (*device).queue).cast::<i16>();
        queue.write(QUEUE_KIND);
        queue.add(1).write(size_of::<[u64; 5]>() as i16);
        ListEntry::begin((&raw mut (*device).queue[1]).cast());
        let lock = (&raw mut (*device).lock).cast::<Header>();
        Header::begin(lock, kind::SYNCHRONIZATION_EVENT, 1);
        let own_name = if characteristics & NAMES_ITSELF != 0 && letters(name).is_none() {
            Some(new_name().ok_or(INSUFFICIENT_RESOURCES)?)
        } else {
            None
        };
        let name = own_name.as_ref().map_or(name, Text::as_unicode);
        if let Some((letters, len)) = letters(name) {
            let named = machine::serve(Service::NameDevice, [letters, len, device as u64, 0]);
            if let Err(status) = named {
                object::dereference(made);
                return Err(status);
            }
            (*device).flags |= HAS_NAME;
            let letters = core::slice::from_raw_parts(letters as *const u16, len as usize / 2);
            set_name(device, letters);
        }
        let _stacks = STACKS.lock();
        (*device).next = Driver::devices(driver).read();
        Driver::devices(driver).write(device);
        Ok(device)
    }
}

pub(crate) unsafe fn delete(device: *mut Device) {
    unsafe {
        exports::forget_timer(device);
        if (*device).flags & HAS_NAME != 0 {
            let _ = machine::serve(Service::ForgetDevice, [device as u64, 0, 0, 0]);
        }
        let was_attached = {
            let _stacks = STACKS.lock();
            let above = (*device).attached;
            let below = (*(*device).extension).attached_to;
            if !above.is_null() {
                (*(*above).extension).attached_to = ptr::null_mut();
            }
            if !below.is_null() {
                (*below).attached = ptr::null_mut();
            }
            list::unlink(Driver::devices((*device).driver), device, |device| {
                &raw mut (*device).next
            });
            !above.is_null() || !below.is_null()
        };
        if was_attached {
            exports::tell_wanted();
        }
        object::dereference(NonNull::new_unchecked(device.cast()));
    }
}

pub(crate) unsafe fn link(name: *const UnicodeString, target: *const UnicodeString) -> u32 {
    let (Some((name, name_len)), Some((target, target_len))) =
        (unsafe { letters(name) }, unsafe { letters(target) })
    else {
        return INVALID_PARAMETER;
    };
    let made = machine::serve(Service::Link, [name, name_len, target, target_len]);
    made.err().unwrap_or(0)
}

pub(crate) unsafe fn unlink(name: *const UnicodeString) -> u32 {
    let Some((name, len)) = (unsafe { letters(name) }) else {
        return INVALID_PARAMETER;
    };
    let done = machine::serve(Service::Unlink, [name, len, 0, 0]);
    done.err().unwrap_or(0)
}

pub(crate) unsafe fn find_named(name: *const UnicodeString) -> Result<*mut Device, u32> {
    let (name, len) = unsafe { letters(name) }.ok_or(INVALID_PARAMETER)?;
    let found = machine::serve(Service::FindDevice, [name, len, 0, 0])?;
    if found == 0 {
        return Err(NO_SUCH_DEVICE);
    }
    Ok(found as *mut Device)
}

unsafe fn highest_above(device: *mut Device) -> *mut Device {
    let mut at = device;
    unsafe {
        while !(*at).attached.is_null() {
            at = (*at).attached;
        }
    }
    at
}

pub(crate) unsafe fn highest(device: *mut Device) -> *mut Device {
    let _stacks = STACKS.lock();
    unsafe { highest_above(device) }
}

pub(crate) unsafe fn lower(device: *mut Device) -> *mut Device {
    let _stacks = STACKS.lock();
    unsafe { (*(*device).extension).attached_to }
}

pub(crate) unsafe fn attach(device: *mut Device, to: *mut Device) -> *mut Device {
    let below = unsafe { attach_above(device, to) };
    exports::tell_wanted();
    below
}

unsafe fn attach_above(device: *mut Device, to: *mut Device) -> *mut Device {
    let _stacks = STACKS.lock();
    unsafe {
        let below = highest_above(to);
        (*below).attached = device;
        (*device).stack_len = (*below).stack_len + 1;
        (*device).alignment = (*below).alignment;
        (*device).sector_len = (*below).sector_len;
        (*(*device).extension).attached_to = below;
        below
    }
}

pub(crate) unsafe fn detach(from: *mut Device) {
    unsafe {
        let _stacks = STACKS.lock();
        let above = (*from).attached;
        if !above.is_null() {
            (*(*above).extension).attached_to = ptr::null_mut();
            (*from).attached = ptr::null_mut();
        }
    }
    exports::tell_wanted();
}

pub(crate) unsafe fn forget_device(device: NonNull<u8>) {
    unsafe {
        let whole = device.cast::<Whole>().as_ptr();
        let name = NonNull::new((*whole).name.letters);
        if let Some(name) = name {
            memory::give_back(name.cast());
        }
    }
}

pub(super) unsafe fn set_name(device: *mut Device, name: &[u16]) {
    let len = size_of_val(name) as u64;
    let Some(kept) = memory::take(len as usize + 2, TAG) else {
        return;
    };
    unsafe {
        let kept = kept.cast::<u16>().as_ptr();
        copy_letters(name.as_ptr() as u64, len, kept);
        (*device.cast::<Whole>()).name = UnicodeString {
            len: len as u16,
            room: len as u16 + 2,
            letters: kept,
        };
    }
}

pub(crate) unsafe fn name_of(device: *mut Device) -> UnicodeString {
    unsafe { (*device.cast::<Whole>()).name }
}

pub(crate) unsafe fn set_current(device: *mut Device, irp: *mut Irp) {
    unsafe { (*device).current = irp as u64 };
}

pub(crate) unsafe fn queue_of(device: *mut Device) -> *mut u64 {
    unsafe { (&raw mut (*device).queue).cast() }
}

pub(crate) unsafe fn node_place(device: *mut Device) -> *mut u64 {
    unsafe { &raw mut (*(*device).extension).node }
}

pub(crate) unsafe fn power_flags(device: *mut Device) -> *mut u32 {
    unsafe { &raw mut (*(*device).extension).power_flags }
}

pub(crate) unsafe fn mark_enumerated(device: *mut Device) {
    const IS_ENUMERATED: u32 = 0x1000;
    unsafe { (*device).flags = (*device).flags & !IS_INITIALIZING | IS_ENUMERATED };
}

pub(crate) unsafe fn timer_of(device: *mut Device) -> *mut u64 {
    unsafe { &raw mut (*device).timer }
}

pub(crate) unsafe fn next_of(device: *mut Device) -> *mut Device {
    unsafe { (*device).next }
}

pub(super) unsafe fn copy_letters(address: u64, len: u64, to: *mut u16) {
    unsafe {
        let count = (len / 2) as usize;
        if count != 0 {
            ptr::copy_nonoverlapping(address as *const u16, to, count);
        }
        to.add(count).write(0);
    }
}
