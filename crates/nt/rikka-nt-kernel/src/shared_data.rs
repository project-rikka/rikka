use std::io;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::Duration;

use rikka_nt_abi::architecture;
use rikka_nt_abi::layout::shared;
use rustix::fs::MemfdFlags;
use rustix::mm::{MapFlags, ProtFlags};
use rustix::time::{ClockId, clock_gettime};

use crate::counter;
use crate::cpu::{COMPAT_POINTER, compat_address, compat_page, describe_vectors, entry_address};
use crate::processor::abilities;
use crate::services::CHANGE_STAMP;
use crate::topology::Topology;

pub(crate) const ENTRY_POINTER: u32 = shared::ADDRESS as u32 + 0x1000;

pub(crate) const COMPAT_PAGE: u32 = shared::ADDRESS as u32 + 0x2000;

pub(crate) const COUNTER_PAGE: u32 = shared::ADDRESS as u32 + 0x3000;

pub(crate) const UNIX_EPOCH_IN_TICKS: i64 = 116_444_736_000_000_000;
const TICKS_PER_SECOND: i64 = 10_000_000;
const NANOSECONDS_PER_TICK: i64 = 100;
const TICK: Duration = Duration::from_micros(15_625);
const TICK_IN_INTERRUPT_TIME: u64 = 156_250;
const TICK_COUNT_MULTIPLIER: u32 = 0x0fa0_0000;
const LEN: usize = 0x1000;

const PRODUCT_WORKSTATION: u32 = 1;
const TAKES_SEVERAL_SESSIONS: u32 = 0x100;
const TERMINAL: u32 = 0x10;
const SINGLE_USER_TERMINAL: u32 = 0x100;
const NX_ALWAYS_ON: u8 = 1;
const CYCLES_PER_YIELD: u16 = 40;

fn ticks(clock: ClockId) -> i64 {
    let time = clock_gettime(clock);
    time.tv_sec * TICKS_PER_SECOND + time.tv_nsec / NANOSECONDS_PER_TICK
}

pub(crate) fn system_time() -> i64 {
    ticks(ClockId::Realtime) + UNIX_EPOCH_IN_TICKS
}

/// The time since the system started in 100 ns units, sleep included.
pub fn interrupt_time() -> u64 {
    ticks(ClockId::Boottime) as u64
}

/// The milliseconds `GetTickCount` answers with, which move on with each tick.
pub fn tick_milliseconds() -> u64 {
    let count = match WRITTEN.get() {
        Some(page) => page.number(shared::TICK_COUNT).load(Ordering::Acquire),
        None => interrupt_time() / TICK_IN_INTERRUPT_TIME,
    };
    (count * u64::from(TICK_COUNT_MULTIPLIER)) >> 24
}

/// The clock relative timeouts are measured on.
pub fn monotonic_nanoseconds() -> u64 {
    let time = clock_gettime(ClockId::Monotonic);
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

pub(crate) fn realtime_nanoseconds() -> u64 {
    let time = clock_gettime(ClockId::Realtime);
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

struct Page(*mut u8);

unsafe impl Send for Page {}
unsafe impl Sync for Page {}

impl Page {
    fn put<T: Copy>(&self, offset: usize, value: T) {
        unsafe { self.0.add(offset).cast::<T>().write_unaligned(value) };
    }

    fn put_time(&self, offset: usize, value: u64) {
        let word = |at: usize| unsafe { &*self.0.add(offset + at).cast::<AtomicU32>() };
        let (low, high) = (value as u32, (value >> 32) as u32);
        word(8).store(high, Ordering::Release);
        word(0).store(low, Ordering::Release);
        word(4).store(high, Ordering::Release);
    }

    fn number(&self, offset: usize) -> &AtomicU64 {
        unsafe { &*self.0.add(offset).cast::<AtomicU64>() }
    }

    fn advance(&self, at: usize, counter_at: usize, time: u64, counter: u64) {
        const SMALL: u64 = 1000;
        let high = u64::from(unsafe { self.0.add(at + 4).cast::<u32>().read() });
        let low = u64::from(unsafe { self.0.add(at).cast::<u32>().read() });
        let known = high << 32 | low;
        let passed = counter.wrapping_sub(self.number(counter_at).load(Ordering::Relaxed));
        let expected = known.wrapping_add(passed);
        let is_small = expected > time && expected - time < SMALL;
        self.put_time(at, if is_small { expected } else { time });
        self.number(counter_at).store(counter, Ordering::Release);
    }

    fn tick(&self) {
        let lock = self.number(shared::TIME_LOCK);
        lock.fetch_add(1, Ordering::AcqRel);
        let (interrupt, system) = (interrupt_time(), system_time() as u64);
        let counter = counter::value() as u64;
        self.advance(
            shared::INTERRUPT_TIME,
            shared::INTERRUPT_TIME_COUNTER,
            interrupt,
            counter,
        );
        self.advance(
            shared::SYSTEM_TIME,
            shared::SYSTEM_TIME_COUNTER,
            system,
            counter,
        );
        let count = interrupt / TICK_IN_INTERRUPT_TIME;
        self.number(shared::TICK_COUNT)
            .store(count, Ordering::Release);
        self.put(shared::TICK_COUNT + 8, (count >> 32) as u32);
        lock.fetch_add(1, Ordering::AcqRel);
    }

    fn fill(&self) {
        for (index, unit) in "C:\\Windows".encode_utf16().enumerate() {
            self.put(shared::SYSTEM_ROOT + index * 2, unit);
        }
        let system = rustix::system::sysinfo();
        let pages = system.totalram * u64::from(system.mem_unit) / LEN as u64;
        let processors = Topology::current().processor_count();
        self.put(shared::TICK_COUNT_MULTIPLIER, TICK_COUNT_MULTIPLIER);
        self.put(shared::IMAGE_NUMBER_LOW, 0x8664u16);
        self.put(shared::IMAGE_NUMBER_HIGH, 0x8664u16);
        self.put(shared::LARGE_PAGE_MINIMUM, 0x20_0000u32);
        self.put(shared::PRODUCT_TYPE, PRODUCT_WORKSTATION);
        self.put(shared::PRODUCT_TYPE_IS_VALID, 1u8);
        self.put(shared::NATIVE_ARCHITECTURE, architecture::X64);
        self.put(shared::MAJOR_VERSION, 10u32);
        self.put(shared::MINOR_VERSION, 0u32);
        self.put(shared::SUITE_MASK, TERMINAL | SINGLE_USER_TERMINAL);
        self.put(shared::MITIGATION_POLICIES, NX_ALWAYS_ON);
        self.put(shared::CYCLES_PER_YIELD, CYCLES_PER_YIELD);
        self.put(shared::ACTIVE_CONSOLE, 1u32);
        self.put(shared::PHYSICAL_PAGES, pages as u32);
        self.put(shared::FULL_PHYSICAL_PAGES, pages);
        self.put(shared::QPC_FREQUENCY, counter::FREQUENCY);
        self.put(shared::SHARED_DATA_FLAGS, TAKES_SEVERAL_SESSIONS);
        for (step, shift) in [
            (shared::SYSTEM_TIME_STEP, shared::SYSTEM_TIME_SHIFT),
            (shared::INTERRUPT_TIME_STEP, shared::INTERRUPT_TIME_SHIFT),
        ] {
            const HALF: u64 = 1 << 63;
            self.put(step, HALF);
            self.put(shift, 1u8);
        }
        self.put(shared::COOKIE, interrupt_time() as u32 ^ std::process::id());
        self.put(shared::UNPARKED_PROCESSORS, processors as u16);
        self.put(shared::ACTIVE_PROCESSORS, processors);
        self.put(shared::ACTIVE_GROUPS, 1u8);
        self.put(shared::FEATURE_CHANGE_STAMP, CHANGE_STAMP);
        for feature in abilities().shared() {
            self.put(shared::PROCESSOR_FEATURES + feature, 1u8);
        }
        describe_vectors(|at, number| self.put(shared::XSTATE + at, number));
        self.tick();
    }
}

static WRITTEN: OnceLock<Page> = OnceLock::new();

pub(crate) fn set_build(build: u16) {
    const RELEASED: u32 = 0xf000_0000;
    if let Some(page) = WRITTEN.get() {
        page.put(shared::BUILD_NUMBER, RELEASED | u32::from(build));
    }
}

pub(crate) fn set_boot_id(id: u32) {
    if let Some(page) = WRITTEN.get() {
        page.put(shared::BOOT_ID, id);
    }
}

pub(crate) fn set_seed_version(version: u64) {
    const SEED_VERSION: usize = 0x250;
    if let Some(page) = WRITTEN.get() {
        page.number(SEED_VERSION).store(version, Ordering::Release);
    }
}

pub(crate) fn set_time_zone(bias: i64, id: u32) {
    if let Some(page) = WRITTEN.get() {
        page.put_time(shared::TIME_ZONE_BIAS, bias as u64);
        page.put(shared::TIME_ZONE_ID, id);
    }
}

pub(crate) fn install() -> io::Result<()> {
    let file = rustix::fs::memfd_create("rikka-nt-shared-data", MemfdFlags::CLOEXEC)?;
    const PAGES: usize = 4;
    rustix::fs::ftruncate(&file, (PAGES * LEN) as u64)?;
    let memory = unsafe {
        rustix::mm::mmap(
            std::ptr::null_mut(),
            PAGES * LEN,
            ProtFlags::READ | ProtFlags::WRITE,
            MapFlags::SHARED,
            &file,
            0,
        )?
    };
    let page = Page(memory.cast());
    page.fill();
    page.put(LEN, entry_address());
    page.put(
        (COMPAT_POINTER - shared::ADDRESS as u32) as usize,
        compat_address(),
    );
    for (at, byte) in compat_page().into_iter().enumerate() {
        page.put(2 * LEN + at, byte);
    }
    if let Some(clock) = counter::start() {
        page.put(3 * LEN, clock.reference);
        page.put(shared::QPC_BYPASS, clock.bypass());
    }
    let page = WRITTEN.get_or_init(|| page);
    unsafe {
        rustix::mm::mmap(
            shared::ADDRESS as *mut _,
            2 * LEN,
            ProtFlags::READ,
            MapFlags::SHARED | MapFlags::FIXED_NOREPLACE,
            &file,
            0,
        )?;
        rustix::mm::mmap(
            COMPAT_PAGE as *mut _,
            LEN,
            ProtFlags::READ | ProtFlags::EXEC,
            MapFlags::SHARED | MapFlags::FIXED_NOREPLACE,
            &file,
            2 * LEN as u64,
        )?;
        rustix::mm::mmap(
            COUNTER_PAGE as *mut _,
            LEN,
            ProtFlags::READ,
            MapFlags::SHARED | MapFlags::FIXED_NOREPLACE,
            &file,
            3 * LEN as u64,
        )?;
    }
    rikka_nt_shared::spawn(
        std::thread::Builder::new().name("rikka-nt-clock".into()),
        move || {
            loop {
                std::thread::sleep(TICK);
                page.tick();
            }
        },
    )?;
    Ok(())
}
