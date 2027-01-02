use core::mem::{offset_of, size_of, transmute};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicI32, AtomicPtr, AtomicU8, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{Asking, Call};

use super::device::{Device, highest};
use super::file::{FileObject, note_status};

use crate::dispatcher::{self, Header, kind};
use crate::driver::Driver;
use crate::level::{self, Level, Spin};
use crate::list::ListEntry;
use crate::mdl::{self, Mdl};
use crate::panic::stop;
use crate::status::{INSUFFICIENT_RESOURCES, NOT_SUPPORTED, PENDING};
use crate::thread::Thread;
use crate::{machine, memory};

pub(crate) mod operation {
    pub(crate) const CREATE: u8 = 0;
    pub(crate) const CLOSE: u8 = 2;
    pub(crate) const READ: u8 = 3;
    pub(crate) const WRITE: u8 = 4;
    pub(crate) const QUERY_INFORMATION: u8 = 5;
    pub(crate) const SET_INFORMATION: u8 = 6;
    pub(crate) const FLUSH: u8 = 9;
    pub(crate) const QUERY_VOLUME: u8 = 10;
    pub(crate) const DIRECTORY: u8 = 12;
    pub(crate) const CONTROL: u8 = 14;
    pub(crate) const INTERNAL_CONTROL: u8 = 15;
    pub(crate) const SHUTDOWN: u8 = 16;
    pub(crate) const CLEANUP: u8 = 18;
    pub(crate) const POWER: u8 = 22;
    pub(crate) const PLUG: u8 = 27;
}

mod control {
    pub(super) const IS_PENDING: u8 = 1;
    pub(super) const ON_CANCEL: u8 = 0x20;
    pub(super) const ON_SUCCESS: u8 = 0x40;
    pub(super) const ON_ERROR: u8 = 0x80;
}

const KIND: i16 = 6;
const QUEUE_ENTRY_AT: usize = 0x78;
const TAG: Tag = Tag(u32::from_le_bytes(*b"Irp "));
const IS_OURS: u8 = 0x80;
const IS_PART: u32 = 8;
const MORE_PROCESSING_REQUIRED: u32 = 0xc000_0016;
const NO_MORE_LOCATIONS: u64 = 0x35;
const USES_BUFFER: u32 = 4;
const USES_PAGES: u32 = 0x10;
const USER_MODE: i8 = 1;

pub(crate) type Completion = unsafe extern "win64" fn(*mut Device, *mut Irp, u64) -> u32;
type Cancel = unsafe extern "win64" fn(*mut Device, *mut Irp);
pub(crate) type Operation = unsafe extern "win64" fn(*mut Device, *mut Irp) -> u32;

#[repr(C)]
pub(crate) struct Location {
    pub(crate) major: u8,
    pub(crate) minor: u8,
    pub(crate) flags: u8,
    control: u8,
    pub(crate) parameters: [u64; 4],
    device: *mut Device,
    pub(crate) file: *mut FileObject,
    completion: Option<Completion>,
    context: u64,
}

#[repr(C)]
pub(crate) struct Irp {
    kind: i16,
    len: u16,
    pub(crate) mdl: *mut Mdl,
    flags: u32,
    pub(crate) buffer: u64,
    line: ListEntry,
    pub(crate) status: u32,
    pub(crate) information: u64,
    pub(crate) mode: i8,
    has_pended: u8,
    location_count: i8,
    current_number: i8,
    is_cancelled: AtomicU8,
    cancel_level: Level,
    environment: i8,
    allocation: u8,
    user_block: *mut [u64; 2],
    user_event: *mut Header,
    overlay: [u64; 2],
    cancel: AtomicPtr<()>,
    pub(crate) user_buffer: u64,
    contexts: [u64; 4],
    thread: *mut Thread,
    auxiliary: u64,
    entry: ListEntry,
    current: *mut Location,
    file: *mut FileObject,
    extension: u64,
}

const _: () = {
    assert!(size_of::<Location>() == 0x48);
    assert!(offset_of!(Location, device) == 0x28);
    assert!(size_of::<Irp>() == 0xd0);
    assert!(offset_of!(Irp, status) == 0x30);
    assert!(offset_of!(Irp, mode) == 0x40);
    assert!(offset_of!(Irp, user_block) == 0x48);
    assert!(offset_of!(Irp, cancel) == 0x68);
    assert!(offset_of!(Irp, thread) == 0x98);
    assert!(offset_of!(Irp, current) == 0xb8);
};

impl Irp {
    pub(crate) unsafe fn location(this: *mut Self) -> *mut Location {
        unsafe { (*this).current }
    }

    pub(crate) unsafe fn memory(this: *mut Self) -> u64 {
        unsafe {
            if !(*this).mdl.is_null() {
                Mdl::mapped((*this).mdl)
            } else if (*this).buffer != 0 {
                (*this).buffer
            } else {
                (*this).user_buffer
            }
        }
    }

    pub(crate) unsafe fn copy_location_to_next(this: *mut Self) {
        unsafe {
            let from = (*this).current;
            let to = from.sub(1);
            ptr::copy_nonoverlapping(from, to, 1);
            (*to).completion = None;
            (*to).context = 0;
            (*to).control = 0;
        }
    }

    pub(crate) unsafe fn finish_with(this: *mut Self, status: u32) {
        unsafe {
            (*this).status = status;
            (*this).information = 0;
            complete(this);
        }
    }

    pub(crate) unsafe fn set_cancel(this: *mut Self, routine: u64) {
        unsafe { (*this).cancel.store(routine as *mut (), Ordering::Release) };
    }

    pub(crate) unsafe fn take_cancel(this: *mut Self) -> bool {
        let routine = unsafe { (*this).cancel.swap(ptr::null_mut(), Ordering::AcqRel) };
        !routine.is_null()
    }

    pub(crate) unsafe fn is_cancelled(this: *const Self) -> bool {
        unsafe { (*this).is_cancelled.load(Ordering::Acquire) != 0 }
    }

    pub(crate) unsafe fn finish_cancelling(this: *mut Self) {
        unsafe {
            let before = (*this).cancel_level;
            CANCELLING.release();
            level::lower(before);
        }
    }

    pub(crate) unsafe fn set_context(this: *mut Self, context: u64) {
        unsafe { (*this).contexts[0] = context };
    }

    pub(crate) unsafe fn context(this: *const Self) -> u64 {
        unsafe { (*this).contexts[0] }
    }

    pub(crate) unsafe fn queue_entry(this: *mut Self) -> *mut u8 {
        unsafe { this.byte_add(QUEUE_ENTRY_AT).cast() }
    }

    pub(crate) unsafe fn of_queue_entry(entry: *mut u8) -> *mut Self {
        unsafe { entry.byte_sub(QUEUE_ENTRY_AT).cast() }
    }

    pub(crate) unsafe fn requestor(this: *const Self) -> *mut Thread {
        unsafe { (*this).thread }
    }
}

#[derive(Clone, Copy)]
enum Origin {
    Driver,
    Waiting { event: *mut Header },
    Program { cookie: u64 },
    Built(Copied),
}

#[derive(Clone, Copy)]
struct Copied {
    buffer: *mut u8,
    to: *mut u8,
    room: usize,
}

impl Default for Copied {
    fn default() -> Self {
        Self {
            buffer: ptr::null_mut(),
            to: ptr::null_mut(),
            room: 0,
        }
    }
}

#[repr(C, align(16))]
struct Own {
    origin: Origin,
    line: ListEntry,
    is_question: bool,
}

pub(crate) static CANCELLING: Spin<()> = Spin::new(());
static LINES: Spin<()> = Spin::new(());

unsafe fn own(irp: *mut Irp) -> *mut Own {
    unsafe { irp.cast::<Own>().sub(1) }
}

pub(super) unsafe fn mark_question(irp: *mut Irp) {
    unsafe { (*own(irp)).is_question = true };
}

pub(super) unsafe fn is_question(irp: *mut Irp) -> bool {
    unsafe { (*irp).allocation & IS_OURS != 0 && (*own(irp)).is_question }
}

pub(crate) fn len_for(locations: i8) -> usize {
    size_of::<Irp>() + locations.max(0) as usize * size_of::<Location>()
}

pub(crate) unsafe fn begin(irp: *mut Irp, len: u16, locations: i8) {
    unsafe {
        irp.cast::<u8>().write_bytes(0, len.into());
        (*irp).kind = KIND;
        (*irp).len = len;
        (*irp).location_count = locations;
        (*irp).current_number = locations + 1;
        ListEntry::begin(&raw mut (*irp).line);
        (*irp).current = irp.add(1).cast::<Location>().add(locations as usize);
    }
}

pub(crate) fn allocate(locations: i8) -> Option<*mut Irp> {
    let len = len_for(locations);
    let block = memory::take(size_of::<Own>() + len, TAG)?.cast::<Own>();
    unsafe {
        block.write(Own {
            origin: Origin::Driver,
            line: ListEntry::NONE,
            is_question: false,
        });
        let irp = block.add(1).cast::<Irp>().as_ptr();
        begin(irp, len as u16, locations);
        (*irp).allocation = IS_OURS;
        Some(irp)
    }
}

pub(crate) unsafe fn reuse(irp: *mut Irp, status: u32) {
    unsafe {
        let Irp {
            len,
            location_count,
            allocation,
            ..
        } = irp.read();
        begin(irp, len, location_count);
        (*irp).allocation = allocation;
        (*irp).status = status;
    }
}

pub(crate) unsafe fn set_completion(
    irp: *mut Irp,
    routine: Completion,
    context: u64,
    [on_success, on_error, on_cancel]: [bool; 3],
) {
    let mut flags = 0;
    for (is_wanted, flag) in [
        (on_success, control::ON_SUCCESS),
        (on_error, control::ON_ERROR),
        (on_cancel, control::ON_CANCEL),
    ] {
        if is_wanted {
            flags |= flag;
        }
    }
    unsafe {
        let next = (*irp).current.sub(1);
        (*next).completion = Some(routine);
        (*next).context = context;
        (*next).control = flags;
    }
}

pub(crate) unsafe fn free(irp: *mut Irp) {
    unsafe { memory::give_back(NonNull::new_unchecked(own(irp).cast())) };
}

pub(crate) unsafe fn set_up(irp: *mut Irp, major: u8, file: *mut FileObject) -> *mut Location {
    unsafe {
        let next = (*irp).current.sub(1);
        (*next).major = major;
        (*next).file = file;
        (*irp).file = file;
        (*irp).thread = Thread::current();
        next
    }
}

pub(crate) unsafe extern "win64" fn prepare_call(device: *mut Device, irp: *mut Irp) -> Operation {
    unsafe {
        (*irp).current_number -= 1;
        if (*irp).current_number <= 0 {
            stop(NO_MORE_LOCATIONS, [irp as u64, 0, 0, 0]);
        }
        let location = (*irp).current.sub(1);
        (*irp).current = location;
        (*location).device = device;
        Driver::operation(Device::driver(device), (*location).major)
    }
}

pub(crate) unsafe fn enter(irp: *mut Irp) {
    unsafe {
        (*irp).current_number -= 1;
        (*irp).current = (*irp).current.sub(1);
        (*(*irp).current).control |= control::IS_PENDING;
    }
}

pub(crate) unsafe fn call(device: *mut Device, irp: *mut Irp) -> u32 {
    unsafe { prepare_call(device, irp)(device, irp) }
}

pub(crate) unsafe fn tell_of_shutdown(device: *mut Device) -> Result<u64, u32> {
    unsafe {
        let device = highest(device);
        let irp = allocate((*device).stack_len).ok_or(INSUFFICIENT_RESOURCES)?;
        set_up(irp, operation::SHUTDOWN, ptr::null_mut());
        send_and_wait(device, irp)
    }
}

pub(crate) struct PlugRequest {
    pub(crate) major: u8,
    pub(crate) minor: u8,
    pub(crate) parameters: [u64; 4],
}

unsafe fn plug_irp(device: *mut Device, request: &PlugRequest) -> Result<*mut Irp, u32> {
    unsafe {
        let irp = allocate((*device).stack_len + 1).ok_or(INSUFFICIENT_RESOURCES)?;
        let location = set_up(irp, request.major, ptr::null_mut());
        (*location).minor = request.minor;
        (*location).parameters = request.parameters;
        (*irp).status = NOT_SUPPORTED;
        Ok(irp)
    }
}

pub(crate) unsafe fn send_plug(device: *mut Device, request: &PlugRequest) -> Result<u64, u32> {
    unsafe {
        let device = highest(device);
        let irp = plug_irp(device, request)?;
        send_and_wait(device, irp)
    }
}

pub(crate) unsafe fn begin_plug(
    device: *mut Device,
    request: &PlugRequest,
    routine: Completion,
    context: u64,
) -> Result<(*mut Device, *mut Irp), u32> {
    unsafe {
        let device = highest(device);
        let irp = plug_irp(device, request)?;
        set_completion(irp, routine, context, [true; 3]);
        Ok((device, irp))
    }
}

pub(crate) unsafe fn allocate_part_of(master: *mut Irp, locations: i8) -> Option<*mut Irp> {
    let irp = allocate(locations)?;
    unsafe {
        (*irp).flags |= IS_PART;
        (*irp).buffer = master as u64;
        (*irp).thread = (*master).thread;
    }
    Some(irp)
}

unsafe fn finish_part(irp: *mut Irp) {
    unsafe {
        let master = (*irp).buffer as *mut Irp;
        if !(*irp).mdl.is_null() {
            mdl::free((*irp).mdl);
        }
        free(irp);
        let parts = AtomicI32::from_ptr((&raw mut (*master).buffer).cast());
        if parts.fetch_sub(1, Ordering::AcqRel) == 1 {
            complete(master);
        }
    }
}

pub(crate) unsafe fn send_and_wait(device: *mut Device, irp: *mut Irp) -> Result<u64, u32> {
    let mut block = [0_u64; 2];
    let mut event = [0_u64; 3];
    let event = (&raw mut event).cast::<Header>();
    unsafe {
        Header::begin(event, kind::NOTIFICATION_EVENT, 0);
        (*own(irp)).origin = Origin::Waiting { event };
        (*irp).user_block = &raw mut block;
        call(device, irp);
        dispatcher::wait(&[event], false, ptr::null_mut(), None);
        let status = (&raw const block[0]).read_volatile() as u32;
        let information = (&raw const block[1]).read_volatile();
        if status == 0 {
            Ok(information)
        } else {
            Err(status)
        }
    }
}

pub(crate) unsafe fn complete(irp: *mut Irp) {
    unsafe {
        while (*irp).current_number <= (*irp).location_count {
            let location = (*irp).current;
            let Location {
                control,
                completion,
                context,
                ..
            } = location.read();
            (*irp).has_pended = control & control::IS_PENDING;
            (*irp).current = location.add(1);
            (*irp).current_number += 1;
            let has_above = (*irp).current_number <= (*irp).location_count;
            let is_cancelled = Irp::is_cancelled(irp);
            let is_wanted = if super::is_error((*irp).status) {
                control & control::ON_ERROR != 0
            } else {
                control & control::ON_SUCCESS != 0
            } || is_cancelled && control & control::ON_CANCEL != 0;
            (*location).control = 0;
            if let Some(completion) = completion.filter(|_| is_wanted) {
                let device = if has_above {
                    (*(*irp).current).device
                } else {
                    ptr::null_mut()
                };
                if completion(device, irp, context) == MORE_PROCESSING_REQUIRED {
                    return;
                }
            } else if (*irp).has_pended != 0 && has_above {
                (*(*irp).current).control |= control::IS_PENDING;
            }
        }
        finish(irp);
    }
}

unsafe fn finish(irp: *mut Irp) {
    unsafe {
        if (*irp).flags & IS_PART != 0 {
            return finish_part(irp);
        }
        let (status, information) = ((*irp).status, (*irp).information);
        note_status((*irp).file, status);
        let origin = if (*irp).allocation & IS_OURS != 0 {
            (*own(irp)).origin
        } else {
            Origin::Driver
        };
        match origin {
            Origin::Driver => {
                if let Some(block) = (*irp).user_block.as_mut() {
                    *block = [status.into(), information];
                }
                let event = (*irp).user_event;
                if !event.is_null() {
                    dispatcher::set_signal(event, 1);
                }
            }
            Origin::Built(copied) => {
                if let Some(buffer) = NonNull::new(copied.buffer) {
                    if !super::is_error(status) || status >> 30 == 2 {
                        let len = copied.room.min(information as usize);
                        ptr::copy_nonoverlapping(copied.buffer, copied.to, len);
                    }
                    memory::give_back(buffer);
                }
                if !(*irp).mdl.is_null() {
                    mdl::free((*irp).mdl);
                }
                let (block, event) = ((*irp).user_block, (*irp).user_event);
                free(irp);
                if let Some(block) = block.as_mut() {
                    *block = [status.into(), information];
                }
                if !event.is_null() {
                    dispatcher::set_signal(event, 1);
                }
            }
            Origin::Waiting { event } => {
                (*irp).user_block.write([status.into(), information]);
                free(irp);
                dispatcher::set_signal(event, 1);
            }
            Origin::Program { cookie } => {
                {
                    let _lines = LINES.lock();
                    ListEntry::remove(&raw mut (*own(irp)).line);
                }
                if !(*irp).mdl.is_null() {
                    mdl::free((*irp).mdl);
                }
                free(irp);
                let told = [cookie, status.into(), information, 0, 0, 0];
                machine::ask(Call::Completed, told);
            }
        }
    }
}

pub(crate) unsafe fn cancel(irp: *mut Irp) -> bool {
    let held = CANCELLING.lock();
    unsafe {
        (*irp).is_cancelled.store(1, Ordering::Release);
        let routine = (*irp).cancel.swap(ptr::null_mut(), Ordering::AcqRel);
        if routine.is_null() {
            return false;
        }
        (*irp).cancel_level = held.leak();
        let routine: Cancel = transmute(routine);
        routine((*(*irp).current).device, irp);
    }
    true
}

unsafe fn irp_of(line: *mut ListEntry) -> *mut Irp {
    unsafe {
        line.byte_sub(offset_of!(Own, line))
            .cast::<Own>()
            .add(1)
            .cast()
    }
}

unsafe fn find(file: *mut FileObject, is_wanted: impl Fn(&Own, &Irp) -> bool) -> Option<*mut Irp> {
    let _lines = LINES.lock();
    unsafe {
        let head = &raw mut (*file).requests;
        let mut line = (*head).next;
        while !ptr::eq(line, head) {
            let irp = irp_of(line);
            if is_wanted(&*own(irp), &*irp) {
                return Some(irp);
            }
            line = (*line).next;
        }
    }
    None
}

pub(crate) unsafe fn cancel_asked(file: *mut FileObject, cookie: u64) {
    let is_it = |own: &Own, _: &Irp| matches!(own.origin, Origin::Program { cookie: known } if known == cookie);
    if let Some(irp) = unsafe { find(file, is_it) } {
        unsafe { cancel(irp) };
    }
}

pub(super) unsafe fn cancel_all_of(file: *mut FileObject) {
    let is_untold = |_: &Own, irp: &Irp| irp.is_cancelled.load(Ordering::Acquire) == 0;
    while let Some(irp) = unsafe { find(file, is_untold) } {
        unsafe { cancel(irp) };
    }
}

pub(crate) unsafe fn ask(asking: &Asking) -> Result<u64, u32> {
    const IN_PAGES: u64 = 1;
    const OUT_PAGES: u64 = 2;
    const RAW: u64 = 3;
    let major = asking.major as u8;
    unsafe {
        let file = asking.file as *mut FileObject;
        let device = highest((*file).device);
        let irp = allocate((*device).stack_len).ok_or(INSUFFICIENT_RESOURCES)?;
        let location = set_up(irp, major, file);
        (*irp).mode = USER_MODE;
        let method = asking.code & RAW;
        let (is_buffered, has_pages) = if major == operation::CONTROL {
            (method != RAW, matches!(method, IN_PAGES | OUT_PAGES))
        } else {
            let flags = (*device).flags;
            (flags & USES_BUFFER != 0, flags & USES_PAGES != 0)
        };
        if has_pages && asking.output_len != 0 {
            let Some(pages) = mdl::describe(asking.output, asking.output_len as u32) else {
                free(irp);
                return Err(INSUFFICIENT_RESOURCES);
            };
            (*irp).mdl = pages;
        }
        if major == operation::CONTROL {
            (*location).parameters = [
                asking.output_len,
                asking.input_len,
                asking.code,
                asking.raw_input,
            ];
            if is_buffered {
                (*irp).buffer = asking.input;
            }
        } else {
            (*location).parameters = [asking.output_len, 0, asking.offset, 0];
            if is_buffered {
                (*irp).buffer = asking.output;
            }
        }
        (*irp).user_buffer = asking.raw_output;
        let own = own(irp);
        (*own).origin = Origin::Program {
            cookie: asking.cookie,
        };
        {
            let _lines = LINES.lock();
            ListEntry::insert_before(&raw mut (*file).requests, &raw mut (*own).line);
        }
        call(device, irp);
    }
    Ok(PENDING.into())
}

pub(crate) struct ControlRequest {
    pub(crate) code: u32,
    pub(crate) input: *const u8,
    pub(crate) input_len: u32,
    pub(crate) output: *mut u8,
    pub(crate) output_len: u32,
    pub(crate) is_internal: bool,
    pub(crate) event: *mut Header,
    pub(crate) block: *mut [u64; 2],
}

pub(crate) unsafe fn build_control(
    device: *mut Device,
    request: &ControlRequest,
) -> Option<*mut Irp> {
    const BUFFERED: u32 = 0;
    const RAW: u32 = 3;
    let (input_len, output_len) = (request.input_len as usize, request.output_len as usize);
    let method = request.code & RAW;
    unsafe {
        let irp = allocate((*device).stack_len)?;
        let major = if request.is_internal {
            operation::INTERNAL_CONTROL
        } else {
            operation::CONTROL
        };
        let location = set_up(irp, major, ptr::null_mut());
        (*location).parameters = [
            output_len as u64,
            input_len as u64,
            request.code.into(),
            request.input as u64,
        ];
        (*irp).user_block = request.block;
        (*irp).user_event = request.event;
        (*irp).user_buffer = request.output as u64;
        let mut copied = Copied::default();
        let len = if method == BUFFERED {
            input_len.max(output_len)
        } else {
            input_len
        };
        if method != RAW && len != 0 {
            let Some(buffer) = memory::take(len, TAG) else {
                free(irp);
                return None;
            };
            if input_len != 0 {
                ptr::copy_nonoverlapping(request.input, buffer.as_ptr(), input_len);
            }
            (*irp).buffer = buffer.as_ptr() as u64;
            copied = Copied {
                buffer: buffer.as_ptr(),
                to: request.output,
                room: if method == BUFFERED { output_len } else { 0 },
            };
        }
        if method != RAW && method != BUFFERED && output_len != 0 {
            let Some(pages) = mdl::describe(request.output as u64, request.output_len) else {
                if let Some(buffer) = NonNull::new(copied.buffer) {
                    memory::give_back(buffer);
                }
                free(irp);
                return None;
            };
            (*irp).mdl = pages;
        }
        (*own(irp)).origin = Origin::Built(copied);
        Some(irp)
    }
}

pub(crate) struct TransferRequest {
    pub(crate) major: u8,
    pub(crate) buffer: *mut u8,
    pub(crate) len: u32,
    pub(crate) offset: u64,
    pub(crate) event: *mut Header,
    pub(crate) block: *mut [u64; 2],
}

pub(crate) unsafe fn build_transfer(
    device: *mut Device,
    request: &TransferRequest,
) -> Option<*mut Irp> {
    unsafe {
        let irp = allocate((*device).stack_len)?;
        let location = set_up(irp, request.major, ptr::null_mut());
        (*location).parameters = [request.len.into(), 0, request.offset, 0];
        (*irp).user_block = request.block;
        (*irp).user_event = request.event;
        (*irp).user_buffer = request.buffer as u64;
        let mut copied = Copied::default();
        let flags = (*device).flags;
        let len = request.len as usize;
        if len != 0 && flags & USES_BUFFER != 0 {
            let Some(buffer) = memory::take(len, TAG) else {
                free(irp);
                return None;
            };
            let is_read = request.major == operation::READ;
            if !is_read {
                ptr::copy_nonoverlapping(request.buffer, buffer.as_ptr(), len);
            }
            (*irp).buffer = buffer.as_ptr() as u64;
            copied = Copied {
                buffer: buffer.as_ptr(),
                to: request.buffer,
                room: if is_read { len } else { 0 },
            };
        } else if len != 0 && flags & USES_PAGES != 0 {
            let Some(pages) = mdl::describe(request.buffer as u64, request.len) else {
                free(irp);
                return None;
            };
            (*irp).mdl = pages;
        }
        (*own(irp)).origin = Origin::Built(copied);
        Some(irp)
    }
}

unsafe extern "win64" fn note_done(_: *mut Device, _: *mut Irp, event: u64) -> u32 {
    unsafe { dispatcher::set_signal(event as *mut Header, 1) };
    MORE_PROCESSING_REQUIRED
}

pub(crate) unsafe fn call_and_wait(device: *mut Device, irp: *mut Irp) -> u32 {
    let mut event = [0_u64; 3];
    let event = (&raw mut event).cast::<Header>();
    unsafe {
        Header::begin(event, kind::NOTIFICATION_EVENT, 0);
        set_completion(irp, note_done, event as u64, [true; 3]);
        call(device, irp);
        dispatcher::wait_for(event);
        (*irp).status
    }
}

pub(crate) unsafe fn is_synchronous(irp: *mut Irp) -> bool {
    const IS_SYNCHRONOUS: u32 = 4;
    unsafe {
        let file = (*irp).file;
        (*irp).flags & IS_SYNCHRONOUS != 0 || !file.is_null() && FileObject::is_synchronous(file)
    }
}
