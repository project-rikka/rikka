use core::arch::naked_asm;
use core::mem::MaybeUninit;
use core::ptr;

use super::tokens::FILE_MAPPING;
use super::{pool, process, system};

use crate::attributes::Attributes;
use crate::attributes::attribute;
use crate::dispatcher::Header;
use crate::driver::{Driver, UnicodeString};
use crate::exception;
use crate::exports::SystemCallNumber;
use crate::exports::zw;
use crate::io::{self, Device, FileObject, Irp};
use crate::level::{self, Level};
use crate::mdl::{self, Mdl};
use crate::process::Process;
use crate::status::{
    BUFFER_TOO_SMALL, INSUFFICIENT_RESOURCES, INVALID_DEVICE_REQUEST, INVALID_PARAMETER, SUCCESS,
};
use crate::thread::Thread;
use crate::{object, user};

pub(super) unsafe extern "win64" fn create_device(
    driver: *mut Driver,
    own_len: u32,
    name: *const UnicodeString,
    device_type: u32,
    characteristics: u32,
    is_exclusive: u8,
    to: *mut *mut Device,
) -> u32 {
    let is_exclusive = is_exclusive != 0;
    let made = unsafe {
        io::create(
            driver,
            own_len,
            name,
            device_type,
            characteristics,
            is_exclusive,
        )
    };
    match made {
        Ok(device) => {
            unsafe { to.write(device) };
            SUCCESS
        }
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn delete_device(device: *mut Device) {
    unsafe { io::delete(device) };
}

pub(super) unsafe extern "win64" fn create_link(
    name: *const UnicodeString,
    target: *const UnicodeString,
) -> u32 {
    unsafe { io::link(name, target) }
}

pub(super) unsafe extern "win64" fn delete_link(name: *const UnicodeString) -> u32 {
    unsafe { io::unlink(name) }
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn call_driver(device: *mut Device, irp: *mut Irp) -> u32 {
    naked_asm!(
        "mov [rsp + 8], rcx",
        "mov [rsp + 16], rdx",
        "sub rsp, 40",
        "call {prepare}",
        "add rsp, 40",
        "mov rcx, [rsp + 8]",
        "mov rdx, [rsp + 16]",
        "jmp rax",
        prepare = sym io::prepare_call,
    )
}

pub(super) unsafe extern "win64" fn complete_request(irp: *mut Irp, _boost: i8) {
    unsafe { io::complete(irp) };
}

pub(super) unsafe extern "win64" fn allocate_irp(locations: i8, _charges: u8) -> *mut Irp {
    io::allocate(locations).unwrap_or(ptr::null_mut())
}

pub(super) unsafe extern "win64" fn free_irp(irp: *mut Irp) {
    unsafe { io::free(irp) };
}

pub(super) unsafe extern "win64" fn begin_irp(irp: *mut Irp, len: u16, locations: i8) {
    unsafe { io::begin(irp, len, locations) };
}

pub(super) unsafe extern "win64" fn cancel_irp(irp: *mut Irp) -> u8 {
    unsafe { io::cancel(irp) }.into()
}

pub(super) unsafe extern "win64" fn acquire_cancel_lock(level: *mut Level) {
    let before = io::CANCELLING.lock().leak();
    unsafe { level.write(before) };
}

pub(super) unsafe extern "win64" fn release_cancel_lock(to: Level) {
    unsafe {
        io::CANCELLING.release();
        level::lower(to);
    }
}

pub(super) unsafe extern "win64" fn attach_to_stack(
    device: *mut Device,
    to: *mut Device,
) -> *mut Device {
    unsafe { io::attach(device, to) }
}

pub(super) unsafe extern "win64" fn detach_device(from: *mut Device) {
    unsafe { io::detach(from) };
}

pub(super) unsafe extern "win64" fn attached_device(device: *mut Device) -> *mut Device {
    unsafe { io::highest(device) }
}

pub(super) unsafe extern "win64" fn attached_device_reference(device: *mut Device) -> *mut Device {
    unsafe {
        let found = io::highest(device);
        object::reference(ptr::NonNull::new_unchecked(found.cast()));
        found
    }
}

pub(super) unsafe extern "win64" fn lower_device_reference(device: *mut Device) -> *mut Device {
    unsafe {
        let found = io::lower(device);
        if let Some(found) = ptr::NonNull::new(found.cast()) {
            object::reference(found);
        }
        found
    }
}

pub(super) unsafe extern "win64" fn allocate_mdl(
    address: u64,
    count: u32,
    is_secondary: u8,
    _charges: u8,
    irp: *mut Irp,
) -> *mut Mdl {
    let Some(made) = mdl::allocate(address, count) else {
        return ptr::null_mut();
    };
    if let Some(irp) = unsafe { irp.as_mut() } {
        if is_secondary != 0 && !irp.mdl.is_null() {
            unsafe { mdl::append(irp.mdl, made) };
        } else {
            irp.mdl = made;
        }
    }
    made
}

pub(super) unsafe extern "win64" fn create_mdl(
    place: *mut Mdl,
    address: u64,
    len: usize,
) -> *mut Mdl {
    if place.is_null() {
        return mdl::allocate(address, len as u32).unwrap_or(ptr::null_mut());
    }
    unsafe { mdl::begin(place, address, len as u32) };
    place
}

pub(super) unsafe extern "win64" fn free_mdl(mdl: *mut Mdl) {
    unsafe { mdl::free(mdl) };
}

pub(super) unsafe extern "win64" fn build_mdl_of_pool(mdl: *mut Mdl) {
    unsafe {
        mdl::find_pages(mdl);
        (*mdl).flags |= mdl::IS_OF_POOL;
    }
}

unsafe extern "win64" fn try_to_map(mdl: *mut Mdl, mode: u8, address: *mut u64) -> u32 {
    unsafe {
        let mapped = if mode == 0 {
            mdl::map(mdl).ok_or(INSUFFICIENT_RESOURCES)
        } else {
            mdl::map_for_program(mdl)
        };
        match mapped {
            Ok(mapped) => {
                address.write(mapped);
                SUCCESS
            }
            Err(status) => {
                address.write(0);
                if mode == 0 { SUCCESS } else { status }
            }
        }
    }
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn map_pages(
    _mdl: *mut Mdl,
    _mode: u8,
    _cache: u32,
    _wanted: u64,
    _stops: u32,
    _priority: u32,
) -> u64 {
    naked_asm!(
        "sub rsp, 56",
        "lea r8, [rsp + 40]",
        "call {map}",
        "test eax, eax",
        "mov ecx, eax",
        "mov rax, [rsp + 40]",
        "lea rsp, [rsp + 56]",
        "jnz 2f",
        "ret",
        "2:",
        "jmp {raise}",
        map = sym try_to_map,
        raise = sym exception::raise_status,
    )
}

pub(super) unsafe extern "win64" fn unmap_pages(address: u64, mdl: *mut Mdl) {
    if address <= user::HIGHEST_ADDRESS {
        mdl::unmap_of_program(address);
    } else {
        unsafe { mdl::unmap(mdl) };
    }
}

unsafe extern "win64" fn try_to_lock(mdl: *mut Mdl, _mode: u8, access: u32) -> u32 {
    const READS: u32 = 0;
    unsafe { mdl::lock(mdl, access != READS) }
        .err()
        .unwrap_or(SUCCESS)
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn lock_pages(_mdl: *mut Mdl, _mode: u8, _access: u32) {
    naked_asm!(
        "sub rsp, 40",
        "call {lock}",
        "add rsp, 40",
        "test eax, eax",
        "jnz 2f",
        "ret",
        "2:",
        "mov ecx, eax",
        "jmp {raise}",
        lock = sym try_to_lock,
        raise = sym exception::raise_status,
    )
}

pub(super) unsafe extern "win64" fn unlock_pages(mdl: *mut Mdl) {
    unsafe { mdl::unlock(mdl) };
}

pub(super) unsafe extern "win64" fn control_request(
    code: u32,
    device: *mut Device,
    input: *const u8,
    input_len: u32,
    output: *mut u8,
    output_len: u32,
    is_internal: u8,
    event: *mut Header,
    block: *mut [u64; 2],
) -> *mut Irp {
    let request = io::ControlRequest {
        code,
        input,
        input_len,
        output,
        output_len,
        is_internal: is_internal != 0,
        event,
        block,
    };
    unsafe { io::build_control(device, &request) }.unwrap_or(ptr::null_mut())
}

pub(super) unsafe extern "win64" fn find_device(
    name: *const UnicodeString,
    _access: u32,
    file: *mut *mut FileObject,
    device: *mut *mut Device,
) -> u32 {
    if file.is_null() || device.is_null() {
        return INVALID_PARAMETER;
    }
    let opened = unsafe { io::find_named(name) }.and_then(|found| unsafe { io::open_own(found) });
    match opened {
        Ok(opened) => unsafe {
            file.write(opened);
            device.write(io::highest((*opened).device));
            SUCCESS
        },
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn reuse_irp(irp: *mut Irp, status: u32) {
    unsafe { io::reuse(irp, status) };
}

pub(super) unsafe extern "win64" fn set_completion(
    _device: *mut Device,
    irp: *mut Irp,
    routine: io::Completion,
    context: u64,
    on_success: u8,
    on_error: u8,
    on_cancel: u8,
) -> u32 {
    let wanted = [on_success != 0, on_error != 0, on_cancel != 0];
    unsafe { io::set_completion(irp, routine, context, wanted) };
    SUCCESS
}

pub(super) unsafe extern "win64" fn mdl_len(address: u64, count: usize) -> usize {
    mdl::len_for(address, count)
}

pub(super) unsafe extern "win64" fn build_partial_mdl(
    from: *mut Mdl,
    to: *mut Mdl,
    address: u64,
    count: u32,
) {
    unsafe { mdl::build_partial(from, to, address, count) };
}

pub(super) unsafe extern "win64" fn lock_process_pages(
    mdl: *mut Mdl,
    process: *mut Process,
    mode: u8,
    access: u32,
) {
    unsafe {
        let mut kept = MaybeUninit::zeroed();
        process::attach(process, kept.as_mut_ptr());
        let status = try_to_lock(mdl, mode, access);
        process::detach(kept.as_mut_ptr());
        if status != SUCCESS {
            exception::raise(status);
        }
    }
}

pub(super) unsafe extern "win64" fn synchronous_request(
    major: u32,
    device: *mut Device,
    buffer: *mut u8,
    len: u32,
    offset: *const u64,
    event: *mut Header,
    block: *mut [u64; 2],
) -> *mut Irp {
    let request = io::TransferRequest {
        major: major as u8,
        buffer,
        len,
        offset: unsafe { offset.as_ref() }.copied().unwrap_or(0),
        event,
        block,
    };
    unsafe { io::build_transfer(device, &request) }.unwrap_or(ptr::null_mut())
}

pub(super) unsafe extern "win64" fn send_and_wait(device: *mut Device, irp: *mut Irp) -> u32 {
    unsafe { io::call_and_wait(device, irp) }
}

pub(super) unsafe extern "win64" fn attach_safely(
    device: *mut Device,
    to: *mut Device,
    below: *mut *mut Device,
) -> u32 {
    unsafe { below.write(io::attach(device, to)) };
    SUCCESS
}

pub(super) unsafe extern "win64" fn attach_to_name(
    device: *mut Device,
    name: *const UnicodeString,
    below: *mut *mut Device,
) -> u32 {
    match unsafe { io::find_named(name) } {
        Ok(found) => unsafe { attach_safely(device, found, below) },
        Err(status) => status,
    }
}

pub(super) unsafe extern "win64" fn file_system_device(file: *mut FileObject) -> *mut Device {
    unsafe {
        let device = (*file).device;
        io::volume_of(device).map_or(device, |volume| io::Volume::device(volume))
    }
}

pub(super) unsafe extern "win64" fn related_device(file: *mut FileObject) -> *mut Device {
    unsafe { io::highest(file_system_device(file)) }
}

pub(super) unsafe extern "win64" fn devices_of_driver(
    driver: *mut Driver,
    to: *mut *mut Device,
    len: u32,
    count: *mut u32,
) -> u32 {
    unsafe {
        let mut device = Driver::devices(driver).read();
        let mut known = 0;
        let room = len as usize / size_of::<*mut Device>();
        while !device.is_null() {
            if known < room && !to.is_null() {
                object::reference(ptr::NonNull::new_unchecked(device.cast()));
                to.add(known).write(device);
            }
            known += 1;
            device = io::next_of(device);
        }
        count.write(known as u32);
        if known > room {
            BUFFER_TOO_SMALL
        } else {
            SUCCESS
        }
    }
}

pub(super) unsafe extern "win64" fn dos_name(device: *mut Device, to: *mut UnicodeString) -> u32 {
    const LEN: usize = 6;
    unsafe {
        let Some(volume) = io::volume_of(device) else {
            return INVALID_PARAMETER;
        };
        let letters = pool::allocate(0, LEN, u32::from_le_bytes(*b"DosN")).cast::<u16>();
        if letters.is_null() {
            return INSUFFICIENT_RESOURCES;
        }
        letters.write(io::Volume::letter(volume));
        letters.add(1).write(b':'.into());
        letters.add(2).write(0);
        to.write(UnicodeString {
            len: 4,
            room: LEN as u16,
            letters,
        });
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn disk_device(device: *mut Device, to: *mut *mut Device) -> u32 {
    unsafe {
        let Some(volume) = io::volume_of(device) else {
            return INVALID_PARAMETER;
        };
        let disk = io::Volume::disk(volume);
        object::reference(ptr::NonNull::new_unchecked(disk.cast()));
        to.write(disk);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn query_file(
    file: *mut FileObject,
    class: u32,
    len: u32,
    to: *mut u8,
    needed: *mut u32,
) -> u32 {
    let given = [to as u64, len.into(), class.into()];
    unsafe { ask_about(zw!("ZwQueryInformationFile"), file, given, needed) }
}

pub(super) unsafe extern "win64" fn create_file(
    handle: u64,
    access: u32,
    attributes: u64,
    block: u64,
    allocation: u64,
    file_attributes: u32,
    sharing: u32,
    disposition: u32,
    options: u32,
    extended: u64,
    extended_len: u32,
) -> u32 {
    system::invoke(
        zw!("ZwCreateFile"),
        &[
            handle,
            access.into(),
            attributes,
            block,
            allocation,
            file_attributes.into(),
            sharing.into(),
            disposition.into(),
            options.into(),
            extended,
            extended_len.into(),
        ],
    )
}

pub(super) unsafe extern "win64" fn is_synchronous(irp: *mut Irp) -> u8 {
    unsafe { io::is_synchronous(irp) }.into()
}

pub(super) unsafe extern "win64" fn requestor(irp: *const Irp) -> *mut Process {
    unsafe {
        let thread = Irp::requestor(irp);
        if thread.is_null() {
            ptr::null_mut()
        } else {
            (*thread).process
        }
    }
}

pub(super) unsafe extern "win64" fn requestor_id(irp: *const Irp) -> u32 {
    unsafe {
        let process = requestor(irp);
        if process.is_null() {
            0
        } else {
            Process::id(process) as u32
        }
    }
}

pub(super) unsafe extern "win64" fn requestor_session(irp: *const Irp, to: *mut u32) -> u32 {
    unsafe {
        let process = requestor(irp);
        if process.is_null() {
            to.write(u32::MAX);
            return INVALID_PARAMETER;
        }
        to.write((*process).session);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn top_level_irp() -> u64 {
    unsafe { (*Thread::current()).top_level_irp }
}

pub(super) unsafe extern "win64" fn set_top_level_irp(irp: u64) {
    unsafe { (*Thread::current()).top_level_irp = irp };
}

pub(super) unsafe extern "win64" fn is_narrow(irp: *const Irp) -> u8 {
    unsafe {
        let process = if irp.is_null() {
            crate::process::current()
        } else {
            requestor(irp)
        };
        (!process.is_null() && Process::narrow_peb(process) != 0).into()
    }
}

pub(super) unsafe extern "win64" fn notification_event(
    name: *const UnicodeString,
    handle: *mut u64,
) -> *mut u8 {
    unsafe { named_event(name, handle, 0) }
}

pub(super) unsafe extern "win64" fn synchronization_event(
    name: *const UnicodeString,
    handle: *mut u64,
) -> *mut u8 {
    unsafe { named_event(name, handle, 1) }
}

unsafe fn named_event(name: *const UnicodeString, handle: *mut u64, kind: u64) -> *mut u8 {
    const ALL_ACCESS: u64 = 0x001f_0003;
    let named = Attributes::named(name, attribute::OPENS_IF_THERE);
    let given = [handle as u64, ALL_ACCESS, named.address(), kind, 1];
    let status = system::invoke(zw!("ZwCreateEvent"), &given);
    if crate::io::is_error(status) {
        return ptr::null_mut();
    }
    unsafe {
        let found = super::object::bring_of(handle.read(), &object::EVENT);
        found.map_or(ptr::null_mut(), |found| {
            object::dereference(found);
            found.as_ptr()
        })
    }
}

pub(super) unsafe extern "win64" fn map_pages_plainly(mdl: *mut Mdl, mode: u8) -> u64 {
    unsafe { map_pages(mdl, mode, 1, 0, 0, 0) }
}

pub(super) unsafe extern "win64" fn map_reserved(
    _address: u64,
    _tag: u32,
    mdl: *mut Mdl,
    _cache: u32,
) -> u64 {
    unsafe { mdl::map(mdl) }.unwrap_or(0)
}

pub(super) unsafe extern "win64" fn unmap_reserved(_address: u64, _tag: u32, mdl: *mut Mdl) {
    unsafe { mdl::unmap(mdl) };
}

pub(super) unsafe extern "win64" fn asynchronous_request(
    major: u32,
    device: *mut Device,
    buffer: *mut u8,
    len: u32,
    offset: *const u64,
    block: *mut [u64; 2],
) -> *mut Irp {
    unsafe { synchronous_request(major, device, buffer, len, offset, ptr::null_mut(), block) }
}

pub(super) unsafe extern "win64" fn forward_and_wait(device: *mut Device, irp: *mut Irp) -> u8 {
    unsafe {
        Irp::copy_location_to_next(irp);
        io::call_and_wait(device, irp);
    }
    1
}

pub(super) unsafe extern "win64" fn lowest_device_reference(device: *mut Device) -> *mut Device {
    let mut found = device;
    unsafe {
        loop {
            let below = io::lower(found);
            if below.is_null() {
                object::reference(ptr::NonNull::new_unchecked(found.cast()));
                return found;
            }
            found = below;
        }
    }
}

pub(super) unsafe extern "win64" fn allocate_irp_of(
    _device: *mut Device,
    locations: i8,
    charges: u8,
) -> *mut Irp {
    unsafe { allocate_irp(locations, charges) }
}

pub(super) extern "win64" fn file_mapping() -> *const u32 {
    FILE_MAPPING.as_ptr()
}

type Reinitialize = unsafe extern "win64" fn(*mut Driver, *mut u8, u32);

pub(super) unsafe extern "win64" fn reinitialize(
    driver: *mut Driver,
    routine: Reinitialize,
    context: *mut u8,
) {
    unsafe { Driver::reinitialize_later(driver, routine, context) };
}

type FileSystemNotice = unsafe extern "win64" fn(*mut Device, u8);

pub(super) unsafe extern "win64" fn watch_file_systems(
    _driver: *mut Driver,
    routine: FileSystemNotice,
) -> u32 {
    if let Some(device) = io::control_device() {
        unsafe { routine(device, 1) };
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn allocate_part(master: *mut Irp, locations: i8) -> *mut Irp {
    unsafe { io::allocate_part_of(master, locations) }.unwrap_or(ptr::null_mut())
}

unsafe fn ask_about(
    service: SystemCallNumber,
    file: *mut FileObject,
    [to, len, class]: [u64; 3],
    needed: *mut u32,
) -> u32 {
    let Some(handle) = (unsafe { FileObject::handle(file) }) else {
        return INVALID_DEVICE_REQUEST;
    };
    let mut block = [0_u64; 2];
    let told = (&raw mut block) as u64;
    let status = system::invoke(service, &[handle, told, to, len, class]);
    if let Some(needed) = unsafe { needed.as_mut() } {
        *needed = block[1] as u32;
    }
    status
}

pub(super) unsafe extern "win64" fn query_volume(
    file: *mut FileObject,
    class: u32,
    len: u32,
    to: *mut u8,
    needed: *mut u32,
) -> u32 {
    let given = [to as u64, len.into(), class.into()];
    unsafe { ask_about(zw!("ZwQueryVolumeInformationFile"), file, given, needed) }
}

pub(super) unsafe extern "win64" fn set_file(
    file: *mut FileObject,
    class: u32,
    len: u32,
    from: *mut u8,
) -> u32 {
    let given = [from as u64, len.into(), class.into()];
    unsafe { ask_about(zw!("ZwSetInformationFile"), file, given, ptr::null_mut()) }
}

pub(super) unsafe extern "win64" fn dos_path(
    file: *mut FileObject,
    to: *mut *mut UnicodeString,
) -> u32 {
    const DRIVE_LEN: usize = 2;
    unsafe {
        let Some(volume) = io::volume_of((*file).device) else {
            return INVALID_PARAMETER;
        };
        let name = FileObject::name(file);
        let count = usize::from(name.len / 2);
        let whole = size_of::<UnicodeString>() + (DRIVE_LEN + count + 1) * 2;
        let made = pool::allocate(0, whole, u32::from_le_bytes(*b"DosP")).cast::<UnicodeString>();
        if made.is_null() {
            return INSUFFICIENT_RESOURCES;
        }
        let letters = made.add(1).cast::<u16>();
        letters.write(io::Volume::letter(volume));
        letters.add(1).write(b':'.into());
        ptr::copy_nonoverlapping(name.letters, letters.add(DRIVE_LEN), count);
        letters.add(DRIVE_LEN + count).write(0);
        let len = (DRIVE_LEN + count) as u16 * 2;
        made.write(UnicodeString {
            len,
            room: len + 2,
            letters,
        });
        to.write(made);
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn complete_port(
    port: ptr::NonNull<u8>,
    key: u64,
    context: u64,
    status: u32,
    information: u64,
    _charges: u8,
) -> u32 {
    let given = [
        unsafe { crate::foreign::handle(port) },
        key,
        context,
        status.into(),
        information,
    ];
    system::invoke(zw!("ZwSetIoCompletion"), &given)
}
