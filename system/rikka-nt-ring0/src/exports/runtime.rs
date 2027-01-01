use core::cell::UnsafeCell;
use core::ptr;
use core::slice;
use core::sync::atomic::{AtomicU8, AtomicU16, AtomicU32, AtomicU64, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_ring0_abi::{Release, SHARED_PAGE, Service};

use crate::cpu::control;
use crate::driver::UnicodeString;
use crate::exports::zw;
use crate::status::{
    BUFFER_TOO_SMALL, INFO_LENGTH_MISMATCH, INSUFFICIENT_RESOURCES, INVALID_DEVICE_REQUEST,
    INVALID_HANDLE, INVALID_PARAMETER, NOT_FOUND, NOT_SUPPORTED, SUCCESS,
};
use crate::{cpu, exports, image, log, machine, memory, nls, time};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Runt"));

const MAJOR: u32 = 10;
const MINOR: u32 = 0;
const NT_PLATFORM: u32 = 2;
const WORKSTATION: u8 = 1;

pub(super) static BUG_CHECK_DATA: [AtomicU64; 5] = [const { AtomicU64::new(0) }; 5];
pub(super) static IS_DEBUGGED: u8 = 0;
pub(super) static IS_NOT_DEBUGGED: u8 = 1;

pub(crate) fn crash_data() -> *const u8 {
    BUG_CHECK_DATA.as_ptr().cast()
}

static BUILD: AtomicU16 = AtomicU16::new(0);
pub(super) static BUILD_LAB: [AtomicU8; Release::LAB_LEN] =
    [const { AtomicU8::new(0) }; Release::LAB_LEN];
static EXTENDED_BUILD_LAB: [AtomicU8; Release::EXTENDED_LAB_LEN] =
    [const { AtomicU8::new(0) }; Release::EXTENDED_LAB_LEN];
pub(super) static BUILD_GUID: [u8; 37] = *b"ffffffff-ffff-ffff-ffff-ffffffffffff\0";

pub(crate) fn set_release(release: &Release) {
    const IS_RELEASE: u32 = 0xf000_0000;
    BUILD.store(release.build as u16, Ordering::Relaxed);
    BUILD_NUMBER.store(IS_RELEASE | release.build, Ordering::Relaxed);
    let texts = [
        (&BUILD_LAB[..], &release.lab[..]),
        (&EXTENDED_BUILD_LAB[..], &release.extended_lab[..]),
    ];
    for (to, text) in texts {
        for (to, &letter) in to.iter().zip(text) {
            to.store(letter, Ordering::Relaxed);
        }
    }
}

pub(crate) fn build_name() -> *const u8 {
    EXTENDED_BUILD_LAB.as_ptr().cast()
}

pub(super) fn build() -> u32 {
    BUILD.load(Ordering::Relaxed).into()
}

#[repr(C)]
pub(super) struct Version {
    len: u32,
    major: u32,
    minor: u32,
    build: u32,
    platform: u32,
    service_pack: [u16; 128],
}

#[repr(C)]
struct ExtendedVersion {
    version: Version,
    service_pack: [u16; 2],
    suites: u16,
    product: u8,
    reserved: u8,
}

pub(super) unsafe extern "win64" fn version(to: *mut Version) -> u32 {
    unsafe {
        let len = (*to).len;
        (*to).major = MAJOR;
        (*to).minor = MINOR;
        (*to).build = build();
        (*to).platform = NT_PLATFORM;
        (*to).service_pack = [0; 128];
        if len as usize >= size_of::<ExtendedVersion>() {
            let to = to.cast::<ExtendedVersion>();
            (*to).service_pack = [0; 2];
            (*to).suites = 0;
            (*to).product = WORKSTATION;
        }
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn old_version(
    major: *mut u32,
    minor: *mut u32,
    number: *mut u32,
    service_pack: *mut UnicodeString,
) -> u8 {
    unsafe {
        for (to, value) in [(major, MAJOR), (minor, MINOR), (number, build())] {
            if let Some(to) = to.as_mut() {
                *to = value;
            }
        }
        if let Some(text) = service_pack.as_mut() {
            text.len = 0;
        }
    }
    0
}

pub(super) unsafe extern "win64" fn has_version(major: u8, minor: u8) -> u8 {
    (u32::from(major), u32::from(minor)).le(&(6, 0)).into()
}

pub(super) unsafe extern "win64" fn find_routine(name: *const UnicodeString) -> *const () {
    let UnicodeString { len, letters, .. } = unsafe { name.read() };
    let wanted = unsafe { slice::from_raw_parts(letters, usize::from(len / 2)) };
    image::export(wanted).map_or(ptr::null(), |address| address as *const ())
}

pub(super) unsafe extern "win64" fn precise_time(to: *mut u64) {
    unsafe { to.write(time::system_time()) };
}

pub(super) unsafe extern "win64" fn interrupt_time() -> u64 {
    time::interrupt_time()
}

pub(super) extern "win64" fn succeed() -> u32 {
    SUCCESS
}

pub(super) extern "win64" fn accept() -> u8 {
    1
}

pub(super) extern "win64" fn deny() -> u8 {
    0
}

pub(super) extern "win64" fn refuse() -> u32 {
    NOT_SUPPORTED
}

pub(super) extern "win64" fn find_nothing() -> u32 {
    NOT_FOUND
}

pub(super) extern "win64" fn feature_stamp() -> u64 {
    0
}

pub(super) unsafe extern "win64" fn upper_letter(letter: u16) -> u16 {
    nls::upper(letter)
}

pub(super) extern "win64" fn has_no_device() -> u32 {
    INVALID_DEVICE_REQUEST
}

pub(super) extern "win64" fn nothing() -> u64 {
    0
}

pub(super) unsafe extern "win64" fn itself(address: u64) -> u64 {
    address
}

#[repr(transparent)]
pub(super) struct Table<const LEN: usize>(UnsafeCell<[u64; LEN]>);

unsafe impl<const LEN: usize> Sync for Table<LEN> {}

pub(super) static HAL_DISPATCH: Table<128> = Table(UnsafeCell::new([4; 128]));
pub(super) static BUILD_NUMBER: AtomicU32 = AtomicU32::new(0);
pub(super) static GLOBAL_FLAG: u32 = 0;

pub(super) extern "win64" fn find_none() -> u32 {
    u32::MAX
}

pub(super) extern "win64" fn large_system() -> u32 {
    const LARGE: u32 = 2;
    LARGE
}

pub(super) extern "win64" fn no_flags(_name: *const u8, _class: *const u8, to: *mut u64) -> u32 {
    if let Some(to) = unsafe { to.as_mut() } {
        *to = 0;
    }
    SUCCESS
}

pub(super) extern "win64" fn extended_features(wanted: u64) -> u64 {
    const FLOATING_AND_SSE: u64 = 3;
    wanted & FLOATING_AND_SSE
}

pub(super) unsafe extern "win64" fn read_bus(
    kind: u32,
    bus: u32,
    slot: u32,
    to: *mut u8,
    offset: u32,
    len: u32,
) -> u32 {
    const PCI_CONFIGURATION: u32 = 4;
    const CONFIGURATION_LEN: u32 = 4096;
    const NO_VENDOR: [u8; 2] = [0xff; 2];
    if kind != PCI_CONFIGURATION {
        return 0;
    }
    let len = len.min(CONFIGURATION_LEN);
    let Some(held) = memory::take(len as usize, TAG) else {
        return 0;
    };
    let place = u64::from(bus) << 16 | u64::from(slot & 0xff);
    let part = u64::from(offset) << 32 | u64::from(len);
    let read = machine::serve(Service::ReadBus, [place, held.as_ptr() as u64, part, 0]);
    unsafe {
        let told = match read {
            Ok(read) => slice::from_raw_parts(held.as_ptr(), read as usize),
            Err(_) => &NO_VENDOR[..NO_VENDOR.len().min(len as usize)],
        };
        ptr::copy_nonoverlapping(told.as_ptr(), to, told.len());
        memory::give_back(held);
        told.len() as u32
    }
}

pub(super) unsafe extern "win64" fn read_bus_from_start(
    kind: u32,
    bus: u32,
    slot: u32,
    to: *mut u8,
    len: u32,
) -> u32 {
    unsafe { read_bus(kind, bus, slot, to, 0, len) }
}

pub(super) unsafe extern "win64" fn random(seed: *mut u32) -> u32 {
    const MULTIPLIER: u32 = 0x7fff_ffed;
    const ADDEND: u32 = 0x7fff_ffc3;
    const MODULUS: u32 = 0x7fff_ffff;
    let next = unsafe { seed.read() }
        .wrapping_mul(MULTIPLIER)
        .wrapping_add(ADDEND)
        % MODULUS;
    unsafe { seed.write(next) };
    next
}

fn zone_bias() -> i64 {
    const BIAS_AT: u64 = 0x20;
    unsafe { ((SHARED_PAGE + BIAS_AT) as *const i64).read_unaligned() }
}

pub(super) unsafe extern "win64" fn to_local_time(system: *const i64, local: *mut i64) {
    unsafe { local.write(system.read() - zone_bias()) };
}

pub(super) unsafe extern "win64" fn to_system_time(local: *const i64, system: *mut i64) {
    unsafe { system.write(local.read() + zone_bias()) };
}

pub(super) unsafe extern "win64" fn to_local_time_checked(
    system: *const i64,
    local: *mut i64,
) -> u32 {
    unsafe { to_local_time(system, local) };
    SUCCESS
}

pub(super) unsafe extern "win64" fn system_time(to: *mut u64) {
    unsafe { to.write(time::system_time()) };
}

pub(super) unsafe extern "win64" fn interrupt_time_precise(counter: *mut u64) -> u64 {
    if let Some(counter) = unsafe { counter.as_mut() } {
        *counter = time::interrupt_time();
    }
    time::interrupt_time()
}

pub(super) unsafe extern "win64" fn tick_count(to: *mut u64) {
    unsafe { to.write(time::interrupt_time() / time::TICK) };
}

pub(super) extern "win64" fn has_no_table() -> u32 {
    INVALID_HANDLE
}

#[repr(C)]
pub(super) struct Configuration([u32; 8]);

pub(super) extern "win64" fn configuration() -> *const Configuration {
    const LEN: u32 = 0x20;
    static CONFIGURATION: Configuration = Configuration([0, 0, 0, 0, 0, 0, 0, LEN]);
    &raw const CONFIGURATION
}

pub(super) unsafe extern "win64" fn tell_person(
    status: u32,
    text: *const UnicodeString,
    _thread: *mut u8,
) -> u8 {
    let text = unsafe { text.as_ref() }.unwrap_or(&UnicodeString::EMPTY);
    log!("a driver reports {status:#x} {text}");
    1
}

pub(super) unsafe extern "win64" fn assertion_failed(
    _assertion: *const u8,
    _file: *const u8,
    line: u32,
    _message: *const u8,
) {
    log!("assertion of a driver failed in line {line}");
}

pub(super) unsafe extern "win64" fn tell_resolution(
    longest: *mut u32,
    shortest: *mut u32,
    now: *mut u32,
) {
    for place in [longest, shortest, now] {
        unsafe { place.write(time::TICK as u32) };
    }
}

pub(super) extern "win64" fn resolution(_wanted: u32, _is_set: u8) -> u32 {
    time::TICK as u32
}

const SEED_VERSION: u32 = 1;

pub(super) unsafe extern "win64" fn read_shared(which: u32, to: *mut u8, len: u32) -> u32 {
    const LENGTH_MISMATCH: u32 = 0xc000_0206;
    const PLACES: [(u32, u32); 13] = [
        (0x250, 8),
        (0x8, 8),
        (0x20, 8),
        (0x2c, 2),
        (0x2e, 2),
        (0x240, 4),
        (0x26c, 4),
        (0x270, 4),
        (0x2c8, 8),
        (0x2d4, 1),
        (0x2d6, 2),
        (0x2ec, 1),
        (0x2e4, 4),
    ];
    let place = which.checked_sub(SEED_VERSION);
    let Some(&(at, own_len)) = place.and_then(|place| PLACES.get(place as usize)) else {
        return INVALID_PARAMETER;
    };
    if len != own_len {
        return LENGTH_MISMATCH;
    }
    let from = (SHARED_PAGE + u64::from(at)) as *const u8;
    unsafe { ptr::copy_nonoverlapping(from, to, len as usize) };
    SUCCESS
}

pub(super) unsafe extern "win64" fn write_shared(which: u32, from: *const u64, len: u32) -> u32 {
    const VERSION_LEN: u32 = 8;
    if which == SEED_VERSION && len == VERSION_LEN {
        let version = unsafe { from.read_unaligned() };
        let _ = machine::serve(Service::SetSeedVersion, [version, 0, 0, 0]);
    }
    SUCCESS
}

pub(super) extern "win64" fn system_root() -> *const u16 {
    const ROOT_AT: u64 = 0x30;
    (SHARED_PAGE + ROOT_AT) as *const u16
}

pub(super) unsafe extern "win64" fn product_kind(to: *mut u32) -> u8 {
    unsafe { to.write(WORKSTATION.into()) };
    1
}

pub(super) extern "win64" fn suites() -> u32 {
    const SINGLE_USER_TERMINAL: u32 = 0x100;
    SINGLE_USER_TERMINAL
}

pub(super) unsafe extern "win64" fn has_feature(feature: u32) -> u8 {
    const FEATURES_AT: u64 = 0x274;
    const FEATURES: u32 = 64;
    const XSAVE: u32 = 17;
    const SEGMENT_BASES: u32 = 22;
    const AVX: u32 = 39;
    const AVX512: u32 = 41;
    let is_usable = match feature {
        XSAVE | AVX..=AVX512 => cpu::has_turned_on(control::KEEPS_EXTENDED_REGISTERS),
        SEGMENT_BASES => cpu::has_turned_on(control::OPENS_SEGMENT_BASES),
        feature => feature < FEATURES,
    };
    if !is_usable {
        return 0;
    }
    let place = SHARED_PAGE + FEATURES_AT + u64::from(feature);
    unsafe { (place as *const u8).read_volatile() }
}

unsafe fn ask_firmware(action: u32, given: [u32; 2], to: *mut u8, room: u32, len: *mut u32) -> u32 {
    const TABLES: u64 = 76;
    const HEAD_LEN: u32 = 16;
    let Some(block) = memory::take((HEAD_LEN + room) as usize, TAG) else {
        return INSUFFICIENT_RESOURCES;
    };
    unsafe {
        let [provider, table] = given;
        block
            .cast::<[u32; 4]>()
            .write([provider, action, table, room]);
        let mut needed = 0_u32;
        let place = block.as_ptr() as u64;
        let whole = u64::from(HEAD_LEN + room);
        let given = [TABLES, place, whole, (&raw mut needed) as u64];
        let status = exports::invoke(zw!("ZwQuerySystemInformation"), &given);
        let data_len = needed.saturating_sub(HEAD_LEN);
        if let Some(len) = len.as_mut() {
            *len = data_len;
        }
        if status == SUCCESS {
            let data = block.add(HEAD_LEN as usize).as_ptr();
            ptr::copy_nonoverlapping(data, to, data_len.min(room) as usize);
        }
        memory::give_back(block);
        match status {
            INFO_LENGTH_MISMATCH => BUFFER_TOO_SMALL,
            status => status,
        }
    }
}

pub(super) unsafe extern "win64" fn firmware_table(
    provider: u32,
    table: u32,
    to: *mut u8,
    room: u32,
    len: *mut u32,
) -> u32 {
    const GET: u32 = 1;
    unsafe { ask_firmware(GET, [provider, table], to, room, len) }
}

pub(super) unsafe extern "win64" fn firmware_tables(
    provider: u32,
    to: *mut u8,
    room: u32,
    len: *mut u32,
) -> u32 {
    const ENUMERATE: u32 = 0;
    unsafe { ask_firmware(ENUMERATE, [provider, 0], to, room, len) }
}

pub(super) extern "win64" fn unknown_provider() -> u32 {
    const GUID_NOT_FOUND: u32 = 0xc000_0295;
    GUID_NOT_FOUND
}

pub(super) static TRUE: u8 = 1;
pub(super) static NO_COUNT: AtomicU64 = AtomicU64::new(0);
