use core::fmt::{self, Write};
use core::mem::{offset_of, size_of};
use core::ptr;
use core::slice;
use core::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{Loading, LoadingKind, PAGE_LEN, Part};

use crate::io::{self, Device, Irp, Operation};
use crate::level::Spin;
use crate::list;
use crate::space::{self, Rights};
use crate::status::{INVALID_DEVICE_REQUEST, NO_MEMORY};
use crate::{exports, memory, module, object, plug};

const KIND: i16 = 4;
const OPERATIONS: usize = 28;
const TAG: Tag = Tag(u32::from_le_bytes(*b"Driv"));

const INVALID_IMAGE_FORMAT: u32 = 0xc000_007b;

type Status = u32;
type Entry = unsafe extern "win64" fn(*mut Driver, *const UnicodeString) -> Status;
type LibraryEntry = unsafe extern "win64" fn(*const UnicodeString) -> Status;
pub(crate) type AddDevice = unsafe extern "win64" fn(*mut Driver, *mut Device) -> Status;
type Unload = unsafe extern "win64" fn(*mut Driver);

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct UnicodeString {
    pub(crate) len: u16,
    pub(crate) room: u16,
    pub(crate) letters: *mut u16,
}

impl UnicodeString {
    pub(crate) const EMPTY: Self = Self {
        len: 0,
        room: 0,
        letters: ptr::null_mut(),
    };
}

impl fmt::Display for UnicodeString {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let letters =
            (0..usize::from(self.len / 2)).map(|at| unsafe { self.letters.add(at).read() });
        for letter in char::decode_utf16(letters) {
            formatter.write_char(letter.unwrap_or(char::REPLACEMENT_CHARACTER))?;
        }
        Ok(())
    }
}

#[derive(Debug)]
#[repr(C)]
pub(crate) struct FileSystemFilters {
    len: u32,
    pub(crate) before_section: u64,
    pub(crate) after_section: u64,
}

#[derive(Debug)]
#[repr(C)]
struct Extension {
    driver: *mut Driver,
    add_device: u64,
    count: u32,
    service: UnicodeString,
    client: u64,
    filters: *const FileSystemFilters,
    more: [u64; 3],
}

#[derive(Debug)]
#[repr(C)]
pub(crate) struct Driver {
    kind: i16,
    len: i16,
    devices: *mut Device,
    flags: u32,
    start: u64,
    image_len: u32,
    section: u64,
    extension: *mut Extension,
    name: UnicodeString,
    hardware: u64,
    fast_operations: u64,
    entry: u64,
    start_io: u64,
    unload: Option<Unload>,
    operations: [Option<Operation>; OPERATIONS],
}

const _: () = {
    assert!(size_of::<Driver>() == 0x150);
    assert!(offset_of!(Driver, unload) == 0x68);
    assert!(size_of::<Extension>() == 0x50);
    assert!(offset_of!(Extension, filters) == 0x30);
};

#[repr(C)]
struct Made {
    driver: Driver,
    extension: Extension,
    path: UnicodeString,
    key: UnicodeString,
    extensions: *mut u8,
    next: *mut Made,
    later: Option<(Later, *mut u8)>,
}

type Later = unsafe extern "win64" fn(*mut Driver, *mut u8, u32);

const fn wide<const LEN: usize>(text: &[u8; LEN]) -> [u16; LEN] {
    let mut letters = [0; LEN];
    let mut at = 0;
    while at < LEN {
        letters[at] = text[at] as u16;
        at += 1;
    }
    letters
}

struct Line(*mut Made);

unsafe impl Send for Line {}

static DRIVERS: Spin<Line> = Spin::new(Line(ptr::null_mut()));

const HARDWARE_NAME: &[u16] = &wide(b"\\REGISTRY\\MACHINE\\HARDWARE\\DESCRIPTION\\SYSTEM");
const HARDWARE_LEN: u16 = HARDWARE_NAME.len() as u16 * 2;
static HARDWARE: Shared = Shared(UnicodeString {
    len: HARDWARE_LEN,
    room: HARDWARE_LEN,
    letters: HARDWARE_NAME.as_ptr().cast_mut(),
});

#[repr(transparent)]
struct Shared(UnicodeString);

unsafe impl Sync for Shared {}

impl Driver {
    pub(crate) unsafe fn devices(this: *mut Self) -> *mut *mut Device {
        unsafe { &raw mut (*this).devices }
    }

    pub(crate) unsafe fn start_io(this: *const Self) -> u64 {
        unsafe { (*this).start_io }
    }

    pub(crate) unsafe fn add_device(this: *const Self) -> Option<AddDevice> {
        unsafe {
            let routine = (*(*this).extension).add_device;
            (routine != 0).then(|| core::mem::transmute::<u64, AddDevice>(routine))
        }
    }

    pub(crate) unsafe fn filters(this: *const Self) -> *const FileSystemFilters {
        unsafe { (*(*this).extension).filters }
    }

    pub(crate) unsafe fn service(this: *const Self) -> UnicodeString {
        unsafe { (*(*this).extension).service }
    }

    pub(crate) unsafe fn name(this: *const Self) -> UnicodeString {
        unsafe { (*this).name }
    }

    pub(crate) unsafe fn key(this: *mut Self) -> UnicodeString {
        unsafe { (*this.cast::<Made>()).key }
    }

    pub(crate) unsafe fn extensions(this: *mut Self) -> *mut *mut u8 {
        unsafe { &raw mut (*this.cast::<Made>()).extensions }
    }

    pub(crate) unsafe fn reinitialize_later(this: *mut Self, routine: Later, context: *mut u8) {
        unsafe { (*this.cast::<Made>()).later = Some((routine, context)) };
    }

    pub(crate) unsafe fn path(this: *mut Self) -> UnicodeString {
        unsafe { (*this.cast::<Made>()).path }
    }

    pub(crate) unsafe fn operation(this: *mut Self, major: u8) -> Operation {
        unsafe { (*this).operations[usize::from(major) % OPERATIONS] }.unwrap_or(refuse)
    }
}

unsafe fn last_part(path: &UnicodeString) -> UnicodeString {
    unsafe {
        let len = usize::from(path.len / 2);
        let letters = slice::from_raw_parts(path.letters, len);
        let after = letters
            .iter()
            .rposition(|&letter| letter == u16::from(b'\\'));
        let start = after.map_or(0, |after| after + 1);
        UnicodeString {
            len: (len - start) as u16 * 2,
            room: path.room - start as u16 * 2,
            letters: path.letters.add(start),
        }
    }
}

unsafe fn copy_text([address, len]: [u64; 2]) -> Option<UnicodeString> {
    let len = u16::try_from(len).ok()?;
    let letters = memory::take(usize::from(len) + 2, TAG)?
        .cast::<u16>()
        .as_ptr();
    unsafe {
        let count = usize::from(len / 2);
        ptr::copy_nonoverlapping(address as *const u16, letters, count);
        letters.add(count).write(0);
    }
    Some(UnicodeString {
        len,
        room: len + 2,
        letters,
    })
}

unsafe extern "win64" fn refuse(_: *mut Device, irp: *mut Irp) -> Status {
    unsafe {
        (*irp).status = INVALID_DEVICE_REQUEST;
        (*irp).information = 0;
        io::complete(irp);
    }
    INVALID_DEVICE_REQUEST
}

fn protect(loading: &Loading) -> Result<(), Status> {
    let [parts, count] = loading.parts;
    let parts = unsafe { slice::from_raw_parts(parts as *const Part, count as usize) };
    for part in parts {
        let rights = Rights {
            writes: part.writes != 0,
            executes: part.executes != 0,
        };
        let pages = part.len.div_ceil(PAGE_LEN) as usize;
        if !space::protect(part.address, pages, rights) {
            return Err(INVALID_IMAGE_FORMAT);
        }
    }
    Ok(())
}

unsafe fn prepare_library(loading: &Loading) -> Result<u64, Status> {
    unsafe {
        let key = copy_text(loading.key).ok_or(NO_MEMORY)?;
        let entry: LibraryEntry = core::mem::transmute(loading.entry);
        let status = entry(&raw const key);
        memory::give_back(ptr::NonNull::new_unchecked(key.letters.cast()));
        if !io::is_error(status) {
            Ok(0)
        } else {
            Err(status)
        }
    }
}

unsafe fn make(loading: &Loading, operation: Operation) -> Option<*mut Driver> {
    unsafe {
        let made = object::create(&object::DRIVER, size_of::<Made>())?;
        let name = copy_text(loading.name)?;
        let key = copy_text(loading.key)?;
        let path = copy_text(loading.path)?;
        let made = made.cast::<Made>().as_ptr();
        let driver = &raw mut (*made).driver;
        let extension = &raw mut (*made).extension;
        (*made).path = path;
        (*made).key = key;
        (&raw mut (*made).later).write(None);
        extension.write(Extension {
            driver,
            add_device: 0,
            count: 0,
            service: last_part(&key),
            client: 0,
            filters: ptr::null(),
            more: [0; 3],
        });
        driver.write(Driver {
            kind: KIND,
            len: size_of::<Driver>() as i16,
            devices: ptr::null_mut(),
            flags: 0,
            start: loading.base,
            image_len: loading.len as u32,
            section: module::entry(loading.base),
            extension,
            name,
            hardware: &raw const HARDWARE as u64,
            fast_operations: 0,
            entry: loading.entry,
            start_io: 0,
            unload: None,
            operations: [Some(operation); OPERATIONS],
        });
        let mut line = DRIVERS.lock();
        (*made).next = line.0;
        line.0 = made;
        Some(driver)
    }
}

pub(crate) fn built_in(name: &str, operation: Operation) -> Option<*mut Driver> {
    const MOST: usize = 64;
    let mut letters = [0_u16; MOST];
    let mut len = 0;
    for (to, letter) in letters.iter_mut().zip(name.encode_utf16()) {
        *to = letter;
        len += 2;
    }
    let text = [letters.as_ptr() as u64, len];
    let loading = Loading {
        name: text,
        key: text,
        path: text,
        ..Loading::default()
    };
    unsafe { make(&loading, operation) }
}

pub(crate) fn find(is_wanted: impl Fn(&UnicodeString) -> bool) -> Option<ptr::NonNull<Driver>> {
    let line = DRIVERS.lock();
    let mut at = line.0;
    unsafe {
        while !at.is_null() {
            if is_wanted(&(*at).driver.name) {
                let found = ptr::NonNull::new(at.cast::<Driver>())?;
                object::reference(found.cast());
                return Some(found);
            }
            at = (*at).next;
        }
    }
    None
}

pub(crate) unsafe fn load(loading: &Loading) -> Result<u64, Status> {
    if loading.kind == LoadingKind::Preparation as u64 {
        return unsafe { prepare_library(loading) };
    }
    if loading.kind == LoadingKind::Service as u64 {
        return unsafe { start(loading) };
    }
    protect(loading)?;
    if !unsafe { module::note(loading) } {
        return Err(NO_MEMORY);
    }
    if loading.kind == LoadingKind::Library as u64 {
        return Ok(0);
    }
    unsafe { start(loading) }
}

unsafe fn start(loading: &Loading) -> Result<u64, Status> {
    if loading.entry == 0 {
        return Err(INVALID_IMAGE_FORMAT);
    }
    unsafe {
        let driver = make(loading, refuse).ok_or(NO_MEMORY)?;
        let extension = (*driver).extension;
        let entry: Entry = core::mem::transmute(loading.entry);
        let status = entry(driver, &raw const (*driver.cast::<Made>()).key);
        if io::is_error(status) {
            forget(driver);
            return Err(status);
        }
        Device::end_initializing(driver);
        if let Some((later, context)) = (*driver.cast::<Made>()).later.take() {
            (*extension).count += 1;
            later(driver, context, (*extension).count);
        }
        Ok(driver as u64)
    }
}

pub(crate) unsafe fn create(name: *const UnicodeString, entry: u64) -> Status {
    static MADE: AtomicU32 = AtomicU32::new(1);
    const PREFIX: &[u16] = &wide(b"\\Driver\\");
    const DIGITS: usize = 8;
    let mut numbered = [0; PREFIX.len() + DIGITS];
    let (start, digits) = numbered.split_at_mut(PREFIX.len());
    start.copy_from_slice(PREFIX);
    let mut rest = MADE.fetch_add(1, Ordering::Relaxed);
    for digit in digits.iter_mut().rev() {
        *digit = u16::from(b'0') + (rest % 10) as u16;
        rest /= 10;
    }
    unsafe {
        let name = match name.as_ref() {
            Some(name) => [name.letters as u64, name.len.into()],
            None => [numbered.as_ptr() as u64, size_of_val(&numbered) as u64],
        };
        let loading = Loading {
            name,
            key: name,
            path: name,
            entry,
            ..Loading::default()
        };
        let Some(driver) = make(&loading, refuse) else {
            return NO_MEMORY;
        };
        let entry: Entry = core::mem::transmute(entry);
        let status = entry(driver, ptr::null());
        if io::is_error(status) {
            forget(driver);
        } else {
            Device::end_initializing(driver);
        }
        status
    }
}

pub(crate) unsafe extern "win64" fn delete(driver: *mut Driver) {
    unsafe { forget(driver) };
}

unsafe fn forget(driver: *mut Driver) {
    unsafe {
        while let Some(device) = ptr::NonNull::new(Driver::devices(driver).read()) {
            io::delete(device.as_ptr());
        }
        {
            let mut line = DRIVERS.lock();
            list::unlink(&raw mut line.0, driver.cast(), |known| {
                &raw mut (*known).next
            });
        }
        exports::free_extensions(driver);
        for text in [(*driver).name, Driver::key(driver), Driver::path(driver)] {
            memory::give_back(ptr::NonNull::new_unchecked(text.letters.cast()));
        }
        object::dereference(ptr::NonNull::new_unchecked(driver.cast()));
    }
}

pub(crate) unsafe fn unload(driver: *mut Driver) -> Result<(), Status> {
    unsafe {
        let unload = (*driver).unload.ok_or(INVALID_DEVICE_REQUEST)?;
        plug::remove_all_of(driver)?;
        if Device::any_is_used(driver) {
            return Err(INVALID_DEVICE_REQUEST);
        }
        unload(driver);
        forget(driver);
    }
    Ok(())
}
