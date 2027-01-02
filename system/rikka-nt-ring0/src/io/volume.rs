use core::mem::{MaybeUninit, size_of};
use core::ptr::{self, NonNull};
use core::slice;

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{ObjectFacts, Service, VolumeFacts};

use super::device::Device;
use super::file::FileObject;
use super::request::{self, Irp, operation};

use crate::attributes::Attributes;
use crate::attributes::attribute;
use crate::driver::{self, Driver, UnicodeString};
use crate::exports::zw;
use crate::level::Spin;
use crate::status::{INSUFFICIENT_RESOURCES, INVALID_DEVICE_REQUEST};
use crate::{exports, foreign, machine, memory, nls, object};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Vpb "));
const VOLUME_KIND: i16 = 10;
const IS_MOUNTED: u16 = 1;
const DISK_FILE_SYSTEM: u32 = 8;
const DISK: u32 = 7;
const MOST: usize = 26;
const DRIVER_NAME: &str = "\\FileSystem\\Ntfs";
const CONTROL_NAME: [u16; 5] = [0x5c, 0x4e, 0x74, 0x66, 0x73];
const DISK_DRIVER_NAME: &str = "\\Driver\\volmgr";

#[repr(C)]
pub(crate) struct Volume {
    kind: i16,
    len: i16,
    flags: u16,
    label_len: u16,
    device: *mut Device,
    disk: *mut Device,
    serial: u32,
    references: u32,
    label: [u16; 32],
    facts: VolumeFacts,
}

const _: () = assert!(core::mem::offset_of!(Volume, facts) == 0x60);

struct Volumes {
    known: [*mut Volume; MOST],
    count: usize,
    is_known: bool,
    control: *mut Device,
}

unsafe impl Send for Volumes {}

static VOLUMES: Spin<Volumes> = Spin::new(Volumes {
    known: [ptr::null_mut(); MOST],
    count: 0,
    is_known: false,
    control: ptr::null_mut(),
});

fn describe(number: usize) -> Option<VolumeFacts> {
    let mut facts = MaybeUninit::<VolumeFacts>::zeroed();
    let to = facts.as_mut_ptr() as u64;
    let told = machine::serve(Service::DescribeVolume, [number as u64, to, 0, 0]);
    told.ok()?;
    Some(unsafe { facts.assume_init() })
}

unsafe fn mount(
    file_system: *mut Driver,
    disks: *mut Driver,
    facts: &VolumeFacts,
) -> Result<*mut Volume, u32> {
    const STACK_LEN: i8 = 2;
    let made = memory::take(size_of::<Volume>(), TAG).ok_or(INSUFFICIENT_RESOURCES)?;
    let volume = made.cast::<Volume>().as_ptr();
    unsafe {
        let device = super::create(file_system, 0, ptr::null(), DISK_FILE_SYSTEM, 0, false)?;
        let disk = super::create(disks, 0, ptr::null(), DISK, 0, false)?;
        volume.write(Volume {
            kind: VOLUME_KIND,
            len: 0x60,
            flags: IS_MOUNTED,
            label_len: 0,
            device,
            disk,
            serial: facts.serial as u32,
            references: 1,
            label: [0; 32],
            facts: *facts,
        });
        (*device).stack_len = STACK_LEN;
        (*disk).volume = volume;
        super::device::set_name(disk, Volume::name(volume));
        Device::end_initializing(file_system);
        Device::end_initializing(disks);
    }
    Ok(volume)
}

fn learn() -> Result<(), u32> {
    if VOLUMES.lock().is_known {
        return Ok(());
    }
    let mut known = [ptr::null_mut(); MOST];
    let mut count = 0;
    let file_system = driver::built_in(DRIVER_NAME, serve).ok_or(INSUFFICIENT_RESOURCES)?;
    let disks = driver::built_in(DISK_DRIVER_NAME, serve).ok_or(INSUFFICIENT_RESOURCES)?;
    let control =
        unsafe { super::create(file_system, 0, ptr::null(), DISK_FILE_SYSTEM, 0, false) }?;
    unsafe { super::device::set_name(control, &CONTROL_NAME) };
    while let Some(facts) = describe(count).filter(|_| count < MOST) {
        known[count] = unsafe { mount(file_system, disks, &facts) }?;
        count += 1;
    }
    let mut volumes = VOLUMES.lock();
    if !volumes.is_known {
        *volumes = Volumes {
            known,
            count,
            is_known: true,
            control,
        };
    }
    Ok(())
}

pub(crate) fn all() -> impl Iterator<Item = *mut Volume> {
    let _ = learn();
    let volumes = VOLUMES.lock();
    let (known, count) = (volumes.known, volumes.count);
    known.into_iter().take(count)
}

pub(crate) fn control_device() -> Option<*mut Device> {
    learn().ok()?;
    let control = VOLUMES.lock().control;
    (!control.is_null()).then_some(control)
}

impl Volume {
    pub(crate) unsafe fn letter(this: *const Self) -> u16 {
        unsafe { (*this).facts.letter as u16 }
    }

    pub(crate) unsafe fn device(this: *const Self) -> *mut Device {
        unsafe { (*this).device }
    }

    pub(crate) unsafe fn disk(this: *const Self) -> *mut Device {
        unsafe { (*this).disk }
    }

    pub(crate) unsafe fn name<'a>(this: *const Self) -> &'a [u16] {
        unsafe {
            let facts = &(*this).facts;
            &facts.name[..facts.name_len as usize]
        }
    }
}

pub(crate) unsafe fn of_device(device: *const Device) -> Option<*mut Volume> {
    all().find(|&volume| unsafe {
        ptr::eq(Volume::device(volume), device) || ptr::eq(Volume::disk(volume), device)
    })
}

fn is_letter_equal(first: u16, second: u16) -> bool {
    nls::upper(first) == nls::upper(second)
}

pub(super) unsafe fn holding(path: &[u16]) -> Option<(*mut Volume, usize)> {
    let holds = |&volume: &*mut Volume| {
        let name = unsafe { Volume::name(volume) };
        path.len() >= name.len()
            && name.iter().zip(path).all(|(&a, &b)| is_letter_equal(a, b))
            && path
                .get(name.len())
                .is_none_or(|&next| next == u16::from(b'\\'))
    };
    let volume = all().find(holds)?;
    Some((volume, unsafe { Volume::name(volume) }.len()))
}

pub(crate) unsafe fn stand_in(facts: &ObjectFacts) -> Result<NonNull<u8>, u32> {
    learn()?;
    let path = &facts.name[..facts.name_len as usize];
    let found = unsafe { holding(path) };
    let first = all().next().ok_or(INSUFFICIENT_RESOURCES)?;
    let (volume, start) = found.unwrap_or((first, 0));
    unsafe {
        FileObject::stand_in(
            Volume::disk(volume),
            volume,
            &path[start..],
            facts.handle,
            facts.access as u32,
        )
    }
    .map(NonNull::cast)
    .ok_or(INSUFFICIENT_RESOURCES)
}

unsafe fn carry_out(irp: *mut Irp) -> u32 {
    const NO_KEY: u64 = 0;
    unsafe {
        let location = Irp::location(irp);
        let [first, second, third, _] = (*location).parameters;
        let len = u64::from(first as u32);
        let class = u64::from(second as u32);
        let mut block = [0_u64; 2];
        let told = (&raw mut block) as u64;
        let is_about_data = !matches!(
            (*location).major,
            operation::CREATE | operation::CLEANUP | operation::CLOSE
        );
        if request::is_question(irp) {
            return 0;
        }
        let handle = if is_about_data {
            match FileObject::open_handle((*location).file) {
                Ok(handle) => handle,
                Err(status) => return status,
            }
        } else {
            0
        };
        let buffer = Irp::memory(irp);
        let status = match (*location).major {
            operation::CREATE => {
                const OPENED: u64 = 1;
                block[1] = OPENED;
                0
            }
            operation::CLEANUP | operation::CLOSE => 0,
            operation::READ | operation::WRITE => {
                let offset = [third];
                let name = if (*location).major == operation::READ {
                    zw!("ZwReadFile")
                } else {
                    zw!("ZwWriteFile")
                };
                let offset = offset.as_ptr() as u64;
                let given = [handle, 0, 0, 0, told, buffer, len, offset, NO_KEY];
                exports::invoke(name, &given)
            }
            operation::QUERY_INFORMATION => {
                let given = [handle, told, buffer, len, class];
                exports::invoke(zw!("ZwQueryInformationFile"), &given)
            }
            operation::SET_INFORMATION => {
                let given = [handle, told, buffer, len, class];
                exports::invoke(zw!("ZwSetInformationFile"), &given)
            }
            operation::QUERY_VOLUME => {
                let given = [handle, told, buffer, len, class];
                exports::invoke(zw!("ZwQueryVolumeInformationFile"), &given)
            }
            operation::FLUSH => exports::invoke(zw!("ZwFlushBuffersFile"), &[handle, told]),
            operation::DIRECTORY => {
                const RESTARTS: u8 = 1;
                const ONLY_ONE: u8 = 2;
                let flags = (*location).flags;
                let given = [
                    handle,
                    0,
                    0,
                    0,
                    told,
                    buffer,
                    len,
                    u64::from(third as u32),
                    (flags & ONLY_ONE != 0).into(),
                    second,
                    (flags & RESTARTS != 0).into(),
                ];
                exports::invoke(zw!("ZwQueryDirectoryFile"), &given)
            }
            _ => INVALID_DEVICE_REQUEST,
        };
        (*irp).information = block[1];
        status
    }
}

unsafe extern "win64" fn serve(_: *mut Device, irp: *mut Irp) -> u32 {
    unsafe {
        let status = carry_out(irp);
        (*irp).status = status;
        request::complete(irp);
        status
    }
}

pub(super) fn is_filtered() -> bool {
    let volumes = VOLUMES.lock();
    let mut known = volumes.known[..volumes.count].iter();
    known.any(|&volume| unsafe {
        let device = Volume::device(volume);
        !ptr::eq(super::highest(device), device)
    })
}

pub(crate) struct FileOpening {
    pub(crate) access: u32,
    pub(crate) sharing: u16,
    pub(crate) options: u32,
    pub(crate) attributes: u16,
}

pub(crate) unsafe fn ask_filters(path: &UnicodeString, opening: &FileOpening) -> Result<u64, u32> {
    let whole = unsafe { slice::from_raw_parts(path.letters, usize::from(path.len / 2)) };
    let Some((volume, start)) = (unsafe { holding(whole) }) else {
        return Ok(0);
    };
    let access = opening.access;
    unsafe {
        let disk = Volume::disk(volume);
        let made = FileObject::stand_in(disk, volume, &whole[start..], 0, access);
        let file = made.ok_or(INSUFFICIENT_RESOURCES)?;
        let file = file.as_ptr();
        let device = Volume::device(volume);
        let sharing = u64::from(opening.sharing) << 16 | u64::from(opening.attributes);
        let options = opening.options.into();
        let sent = exports::with_access_state(access, |state| {
            let security = [0, state, access.into(), options];
            let given = [security.as_ptr() as u64, options, sharing, 0];
            FileObject::send_to(file, device, operation::CREATE, given)
        });
        if let Err(status) = sent {
            object::dereference(NonNull::new_unchecked(file.cast()));
            return Err(status);
        }
        Ok(file as u64)
    }
}

unsafe fn watched<'a>(address: u64) -> Option<(*mut FileObject, &'a Volume)> {
    let file = address as *mut FileObject;
    unsafe {
        let volume = of_device((*file).device)?;
        Some((file, &*volume))
    }
}

pub(crate) unsafe fn close_watched(address: u64) {
    unsafe {
        if let Some((file, volume)) = watched(address) {
            for major in [operation::CLEANUP, operation::CLOSE] {
                let _ = FileObject::send_to(file, volume.device, major, [0; 4]);
            }
            object::dereference(NonNull::new_unchecked(file.cast()));
        }
    }
}

pub(crate) struct FileDeed {
    pub(crate) major: u64,
    pub(crate) len: u64,
    pub(crate) class: u64,
    pub(crate) offset: u64,
    pub(crate) buffer: u64,
    pub(crate) data: u64,
}

#[repr(C)]
struct SectionQuestion {
    len: u32,
    operation: u8,
    device: *mut Device,
    file: *mut FileObject,
    kind: u32,
    protection: u32,
    more: [u64; 4],
}

const _: () = assert!(size_of::<SectionQuestion>() == 0x40);

unsafe fn ask_about_section(file: *mut FileObject, volume: &Volume, deed: &FileDeed) -> u32 {
    type Before = unsafe extern "win64" fn(*mut SectionQuestion, *mut u64) -> u32;
    type After = unsafe extern "win64" fn(*mut SectionQuestion, u32, u64);
    const MAKES_SECTION: u32 = 1;
    const IS_DONE: u32 = 0x126;
    let mut device = unsafe { super::highest(volume.device) };
    unsafe {
        while !device.is_null() && !ptr::eq(device, volume.device) {
            let filters = Driver::filters(Device::driver(device));
            if let Some(filters) = filters
                .as_ref()
                .filter(|filters| filters.before_section != 0)
            {
                let mut question = SectionQuestion {
                    len: size_of::<SectionQuestion>() as u32,
                    operation: rikka_nt_ring0_abi::SECTION_MAJOR as u8,
                    device,
                    file,
                    kind: MAKES_SECTION,
                    protection: deed.class as u32,
                    more: [0; 4],
                };
                let mut context = 0;
                let before: Before = core::mem::transmute(filters.before_section);
                let status = before(&raw mut question, &raw mut context);
                if super::is_error(status) {
                    return status;
                }
                if filters.after_section != 0 && status != IS_DONE {
                    let after: After = core::mem::transmute(filters.after_section);
                    after(&raw mut question, status, context);
                }
            }
            device = super::lower(device);
        }
    }
    0
}

pub(crate) unsafe fn ask_about_deed(address: u64, deed: &FileDeed) -> u32 {
    unsafe {
        let Some((file, volume)) = watched(address) else {
            return 0;
        };
        if deed.major == rikka_nt_ring0_abi::SECTION_MAJOR {
            return ask_about_section(file, volume, deed);
        }
        let major = deed.major as u8;
        let parameters = match major {
            operation::READ | operation::WRITE => [deed.len, 0, deed.offset, 0],
            operation::DIRECTORY => [deed.len, 0, deed.class, 0],
            _ => [deed.len, deed.class, 0, 0],
        };
        let device = super::highest(volume.device);
        let Some(irp) = request::allocate((*device).stack_len) else {
            return INSUFFICIENT_RESOURCES;
        };
        let location = request::set_up(irp, major, file);
        request::mark_question(irp);
        (*location).parameters = parameters;
        (*irp).mode = 1;
        if matches!(
            major,
            operation::READ | operation::WRITE | operation::DIRECTORY
        ) {
            (*irp).user_buffer = deed.buffer;
        } else {
            (*irp).buffer = deed.data;
        }
        (*irp).information = deed.len;
        request::send_and_wait(device, irp).err().unwrap_or(0)
    }
}

pub(super) fn open_path(path: *const UnicodeString) -> Result<u64, u32> {
    const READS: u64 = 0x0012_0089;
    const SHARES_ALL: u64 = 7;
    const IS_SYNCHRONOUS: u64 = 0x20;
    let named = Attributes::named(path, attribute::IGNORES_CASE);
    let (mut handle, mut block) = (0_u64, [0_u64; 2]);
    let given = [
        (&raw mut handle) as u64,
        READS,
        named.address(),
        (&raw mut block) as u64,
        SHARES_ALL,
        IS_SYNCHRONOUS,
    ];
    match exports::invoke(zw!("ZwOpenFile"), &given) {
        0 => Ok(handle),
        status => Err(status),
    }
}

pub(crate) unsafe fn file_of_path(path: &UnicodeString) -> Result<NonNull<u8>, u32> {
    let handle = open_path(path)?;
    let found = unsafe { foreign::bring(handle, 0) };
    exports::invoke(zw!("ZwClose"), &[handle]);
    found.map(|(file, _)| file)
}
