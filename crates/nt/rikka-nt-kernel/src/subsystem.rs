//! What a subsystem builds on to answer system calls of its own, as the window
//! manager does for `win32u.dll`.

use std::any::Any;
use std::collections::HashMap;
use std::fmt;
use std::ops::Range;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, PoisonError, RwLock, Weak};

use rikka_nt_abi::layout::{narrow_teb, teb};
use rikka_nt_abi::{Handle, NtStatus, ObjectAttributes};
pub use rikka_nt_executive::CodePage;
use rikka_nt_image::{FlatImage, Image};
use rikka_nt_shared::Private;

pub use crate::cpu::{
    Answer, CONTROL_LEN, Calls, Captured, Conversion, DriverFunction, Entry, Frame, HostFunction,
    IS_ARRAY_OF_OBJECTS, LONGEST_CONTENTS, Manner, Order, Postponed, User, call_function,
    call_user, copy_in, copy_out, driver_functions, postponing_functions,
};
pub use crate::devices::fill_random;
use crate::files::{Location, locate};
pub use crate::foreign::Foreign;
pub use crate::hardware::{Card, InputDevice, gamepads, interfaces as device_interfaces};
pub use crate::library::{Library, LibraryFunction, library_import};
use crate::memory::Placement;
pub use crate::memory::Protect;
pub use crate::narrow::Width;
use crate::objects::{self, IoCompletion, Name, Object, Section, SectionContents};
pub use crate::objects::{Deadline, Event, read_text};
pub use crate::operations::{Operation, channel_number, file_behind, open_channel};
use crate::process::Process;
use crate::registry::KeyValue;
pub use crate::services::arguments::{Argument, DONE, Flag, Long, Outcome, Reply, Service};
use crate::services::object::process_of;
use crate::session::Session;
pub use crate::session::{HostFile, RegistryRoot, RegistryValue, ValueData};
use crate::shared_data::UNIX_EPOCH_IN_TICKS;
pub use crate::shared_data::{interrupt_time, monotonic_nanoseconds, tick_milliseconds};
pub use crate::shell::AppShell;
pub use crate::text::from_utf16_bytes;
pub use crate::thread::current_thread_id;
use crate::user_calls::UserCalls;

/// Answers a message sent to a port, on the thread that sent it.
pub type Keeper = fn(&[u8]) -> Vec<u8>;

/// Whether something came or went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Arrived,
    Left,
}

/// A part of the kernel that answers the system calls of one library.
pub trait Subsystem: fmt::Debug + Send + Sync + 'static {
    /// The library whose system calls it answers.
    fn library(&self) -> &'static str;

    /// Its calls by name, without those it does not answer.
    fn services(&self) -> HashMap<&'static str, Entry>;

    /// The ports it answers itself, by their names.
    fn ports(&self) -> &'static [(&'static str, Keeper)] {
        &[]
    }

    /// Fills the `len` bytes a client library connects with.
    fn connect(&self, data: User<u8>, len: u32) -> Result<(), NtStatus>;

    /// Prepares the calling thread for its first call, and marks it so in its
    /// environment block before user mode runs again.
    fn attach_thread(&self) -> Result<(), NtStatus>;

    /// Tells programs that devices came or went; runs in whichever process
    /// noticed.
    fn devices_changed(&self);

    /// Tells programs that the drive of a letter came or went; runs in
    /// whichever process noticed.
    fn volume_changed(&self, letter: char, presence: Presence);

    /// Keeps the screen on for the calling program although nobody is at the
    /// machine, or no longer.
    fn keep_awake(&self, is_wanted: bool);

    /// Tells programs of a report of a gamepad; runs in the process that
    /// follows them.
    fn gamepad_reported(&self, number: u32, report: &[u8]);

    /// What decides how large themes are and how their pictures are kept, for
    /// telling whether those of an earlier session will do.
    fn look(&self) -> Vec<u32> {
        Vec::new()
    }

    /// The bitmaps every process can use because they lie in sections, as
    /// [`Self::restore_shared_bitmaps`] takes them. Adds the sections that are
    /// not among those given.
    fn shared_bitmaps(&self, sections: &mut Vec<ObjectRef>) -> Vec<u8>;

    /// Brings back the bitmaps of an earlier session under the handles they
    /// had, and says whether it could.
    fn restore_shared_bitmaps(&self, sections: &[ObjectRef], saved: &[u8]) -> bool;

    /// The process of the person's shell, started if it does not run yet.
    fn shell(&self) -> Result<u32, NtStatus>;

    /// Starts the shell if it does not run yet, and hides from programs that
    /// there is one. The host of the shell ends any it finds when it starts.
    fn hide_shell(&self);

    /// Lets programs find the shell again.
    fn reveal_shell(&self);

    /// Has the shell show apps as well, which takes the host of the shell.
    fn host_apps(&self);

    /// Forgets a process, which may be the calling one or already gone.
    fn process_exited(&self, process: u32);

    /// Forgets a thread; runs on that thread, after user mode left it.
    fn thread_exited(&self, thread: u32);
}

/// Collects system calls into the map a [`Subsystem`] gives.
#[macro_export]
macro_rules! services {
    ($($name:ident => $service:path,)*) => {
        std::collections::HashMap::from([
            $((stringify!($name), $crate::subsystem::Service::entry($service)),)*
        ])
    };
}

/// Declares functions for programs in their order: those not implemented
/// only with the number of their arguments in brackets, and the places of
/// floating point arguments in parentheses.
#[macro_export]
macro_rules! function_table {
    ($($name:ident $([$count:literal])? $(($($float:literal),+))? $(=> $service:path)?,)*) => {
        &[$($crate::subsystem::DriverFunction {
            name: stringify!($name),
            answer: $crate::subsystem::Answer::kernel_or_missing(
                $crate::subsystem::first_of([$(Some(
                    $crate::subsystem::Service::entry($service),
                ),)? None]),
                0 $(+ $count)?,
            ),
            floats: &[$($($float),+)?],
        }),*]
    };
}

/// The first of some optional things, which lets macros leave one out.
#[doc(hidden)]
#[must_use]
pub const fn first_of<T: Copy, const N: usize>(all: [Option<T>; N]) -> Option<T> {
    all[0]
}

/// The build number of the installed Windows, which some structures its
/// libraries hand over depend on.
pub fn windows_build() -> u16 {
    Session::current().build
}

/// Reserves and commits memory user mode can see.
pub fn allocate(len: usize, protect: Protect) -> Result<Range<usize>, NtStatus> {
    Process::current()
        .memory
        .allocate(len, Placement::ANYWHERE, protect)
}

/// Puts words where user mode can see them for as long as the process runs.
pub fn allocate_static(words: &[u64]) -> Result<u64, NtStatus> {
    let memory = allocate(size_of_val(words), Protect::READ_WRITE)?;
    let start = memory.start as u64;
    User::new(start).write_all(words)?;
    Ok(start)
}

/// Whether the calling program wants the screen to stay on.
#[must_use]
pub fn wants_display() -> bool {
    Process::current().wishes.wants_display()
}

/// Whether the calling thread is one of the program's, which can run its
/// functions.
#[must_use]
pub fn can_call_programs() -> bool {
    crate::cpu::has_block()
}

/// Finds functions of a library of Windows, which it loads into the calling
/// process.
pub fn windows_functions<const LEN: usize>(
    library: &str,
    functions: [&str; LEN],
) -> Result<[u64; LEN], NtStatus> {
    let calls = UserCalls::new()?;
    let library = calls.load(library)?;
    let mut addresses = [0; LEN];
    for (address, function) in addresses.iter_mut().zip(functions) {
        *address = calls.address(library, function)?;
    }
    Ok(addresses)
}

/// Does something for all programs of the person in a process of its own,
/// which may use libraries of Windows and ends with the last of them.
pub fn run_beside_person(routine: fn() -> u32) -> Result<(), NtStatus> {
    crate::session::run_beside_person(routine)
}

/// Tells Windows that the person is logged on, then runs `routine` as Windows
/// Explorer, which is the shell of the person and ends with the last of their
/// programs.
pub fn run_as_shell(routine: fn() -> u32) -> Result<(), NtStatus> {
    let _shared = Private::leave();
    Session::current().logon.ensure_announced();
    crate::session::run_as_shell(routine)
}

/// Takes addresses of the program, where something else can be mapped.
pub fn reserve(len: usize) -> Result<Range<usize>, NtStatus> {
    Process::current().memory.reserve(
        len,
        Placement::ANYWHERE,
        Protect::READ_WRITE,
        crate::memory::Reservation::Memory,
    )
}

/// Gives back memory from [`allocate`] or [`reserve`].
pub fn release(base: usize) -> Result<(), NtStatus> {
    Process::current().memory.release(base, 0).map(drop)
}

/// Maps all of a section a handle means where user mode may write to it, and
/// returns its address.
pub fn map_section(section: Handle) -> Result<u64, NtStatus> {
    let process = Process::current();
    let object = process.handles.get(section)?;
    let section = object.expect::<crate::objects::Section>()?;
    section
        .map(
            &process.memory,
            Placement::ANYWHERE,
            0,
            0,
            Protect::READ_WRITE,
        )
        .map(|range| range.start as u64)
}

/// Gives back what [`map_section`] mapped.
pub fn unmap_section(address: u64) -> Result<(), NtStatus> {
    Process::current()
        .memory
        .unmap(address as usize, false)
        .map(drop)
}

/// The address of the table with the Unicode window routines `user32.dll` gave
/// `ntdll.dll`.
///
/// `RtlRetrieveNtUserPfn` stores the addresses of three tables; this is the one
/// it stores where its second argument, in `rdx`, points.
pub fn window_routines() -> Result<u64, NtStatus> {
    const CODE_LEN: usize = 0x30;
    let start = Session::current().dispatchers.window_routines;
    let code: [u8; CODE_LEN] = User::new(start).read()?;
    let (end, offset) = code
        .windows(10)
        .enumerate()
        .find_map(|(at, code)| match *code {
            [0x48, 0x8d, 0x05, a, b, c, d, 0x48, 0x89, 0x02] => {
                Some((at + 7, i32::from_le_bytes([a, b, c, d])))
            }
            _ => None,
        })
        .ok_or(NtStatus::UNSUCCESSFUL)?;
    Ok((start + end as u64).wrapping_add_signed(offset.into()))
}

/// Memory all processes of the session share, which the kernel writes and user
/// mode may only read. It has to be made before the first process splits off.
#[derive(Debug)]
pub struct SharedMemory {
    section: Section,
    kernel: *mut u8,
    len: usize,
}

unsafe impl Send for SharedMemory {}
unsafe impl Sync for SharedMemory {}

static VIEWS: RwLock<Vec<(usize, u64)>> = RwLock::new(Vec::new());

impl SharedMemory {
    pub fn new(len: usize) -> Result<Self, NtStatus> {
        use rustix::mm::{MapFlags, ProtFlags};

        let section = Section::anonymous(len as u64)?;
        let SectionContents::Data { file, .. } = section.contents() else {
            return Err(NtStatus::UNSUCCESSFUL);
        };
        let kernel = unsafe {
            rustix::mm::mmap(
                std::ptr::null_mut(),
                len,
                ProtFlags::READ | ProtFlags::WRITE,
                MapFlags::SHARED,
                file,
                0,
            )
        }
        .map_err(|_| NtStatus::NO_MEMORY)?;
        Ok(Self {
            section,
            kernel: kernel.cast(),
            len,
        })
    }

    /// Where user mode of the calling process sees the memory, or zero when
    /// there is no room for it.
    pub fn address(&self) -> u64 {
        let key = self.kernel as usize;
        let find = |views: &[(usize, u64)]| {
            let view = views.iter().find(|(kernel, _)| *kernel == key);
            view.map(|(_, user)| *user)
        };
        let known = VIEWS.read().unwrap_or_else(PoisonError::into_inner);
        if let Some(user) = find(&known) {
            return user;
        }
        drop(known);
        let mut views = VIEWS.write().unwrap_or_else(PoisonError::into_inner);
        if let Some(user) = find(&views) {
            return user;
        }
        let mapped = self.section.map(
            &Process::current().memory,
            Placement::ANYWHERE,
            0,
            self.len,
            Protect::READ_ONLY,
        );
        match mapped {
            Ok(range) => {
                let _private = Private::enter();
                views.push((key, range.start as u64));
                range.start as u64
            }
            Err(status) => {
                tracing::error!(%status, "failed to show shared memory");
                0
            }
        }
    }

    /// Has user mode of the calling process see this memory from now on where it
    /// saw `other`, which is as long.
    pub fn take_place_of(&self, other: &Self) -> Result<(), NtStatus> {
        use rustix::mm::{MapFlags, ProtFlags};

        assert_eq!(self.len, other.len);
        let SectionContents::Data { file, .. } = self.section.contents() else {
            return Err(NtStatus::UNSUCCESSFUL);
        };
        let mut views = VIEWS.write().unwrap_or_else(PoisonError::into_inner);
        let replaced = views
            .iter_mut()
            .find(|(kernel, _)| *kernel == other.kernel as usize);
        let Some(view) = replaced else {
            return Ok(());
        };
        unsafe {
            rustix::mm::mmap(
                view.1 as *mut _,
                self.len,
                ProtFlags::READ,
                MapFlags::SHARED | MapFlags::FIXED,
                file,
                0,
            )
        }
        .map_err(|_| NtStatus::NO_MEMORY)?;
        view.0 = self.kernel as usize;
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Reads the value at `offset`.
    ///
    /// # Panics
    ///
    /// Panics when the value reaches beyond the memory.
    pub fn get<T: rikka_nt_abi::Plain>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= self.len);
        unsafe { self.kernel.add(offset).cast::<T>().read_unaligned() }
    }

    /// Writes the value at `offset`.
    ///
    /// # Panics
    ///
    /// Panics when the value reaches beyond the memory.
    pub fn put<T: rikka_nt_abi::Plain>(&self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= self.len);
        unsafe { self.kernel.add(offset).cast::<T>().write_unaligned(value) };
    }

    /// The words at `offset`, which others may change at any time.
    ///
    /// # Panics
    ///
    /// Panics when they reach beyond the memory or are not aligned.
    pub fn words<const COUNT: usize>(&self, offset: usize) -> &[AtomicU32; COUNT] {
        assert!(offset.is_multiple_of(4) && offset + COUNT * 4 <= self.len);
        unsafe { &*self.kernel.add(offset).cast() }
    }

    /// Fills `len` bytes at `offset` with zeros.
    ///
    /// # Panics
    ///
    /// Panics when they reach beyond the memory.
    pub fn clear(&self, offset: usize, len: usize) {
        assert!(offset + len <= self.len);
        unsafe { self.kernel.add(offset).write_bytes(0, len) };
    }
}

/// Bytes of a section the kernel uses in every process, each of which maps them
/// when it first does.
#[derive(Debug)]
pub struct SectionPart {
    section: Arc<Object>,
    offset: usize,
    end: usize,
}

#[derive(Debug)]
struct MappedSection {
    section: Weak<Object>,
    number: u64,
    start: usize,
    len: usize,
}

static MAPPED_SECTIONS: RwLock<Vec<MappedSection>> = RwLock::new(Vec::new());

pub(crate) fn forget_section(number: u64) {
    let is_it = |mapped: &MappedSection| mapped.number == number;
    let known = MAPPED_SECTIONS
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    if !known.iter().any(is_it) {
        return;
    }
    drop(known);
    let mut known = MAPPED_SECTIONS
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    for mapped in known.extract_if(.., |mapped| is_it(mapped)) {
        mapped.unmap();
    }
}

impl MappedSection {
    fn unmap(&self) {
        let _ = unsafe { rustix::mm::munmap(self.start as *mut _, self.len) };
    }
}

impl SectionPart {
    /// The `len` bytes from `offset` on of the section a handle means.
    pub fn new(section: Handle, offset: usize, len: usize) -> Result<Self, NtStatus> {
        Self::of(
            &ObjectRef(Process::current().handles.get(section)?),
            offset,
            len,
        )
    }

    /// The same of a section that is known already.
    pub fn of(section: &ObjectRef, offset: usize, len: usize) -> Result<Self, NtStatus> {
        let SectionContents::Data { len: whole, .. } = section.0.expect::<Section>()?.contents()
        else {
            return Err(NtStatus::INVALID_PARAMETER);
        };
        let whole = whole.load(Ordering::Acquire);
        if offset.checked_add(len).is_none_or(|end| end as u64 > whole) {
            return Err(NtStatus::INVALID_VIEW_SIZE);
        }
        Ok(Self {
            section: section.0.clone(),
            offset,
            end: offset + len,
        })
    }

    pub fn section(&self) -> ObjectRef {
        ObjectRef(self.section.clone())
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    /// A section of its own, for the program to map by the handle.
    pub fn create(len: usize) -> Result<(Self, Handle), NtStatus> {
        let _shared = Private::leave();
        const ALL_ACCESS: u32 = 0x000f_001f;
        let section = Object::Section(Section::anonymous(len as u64)?);
        let handles = &Process::current().handles;
        let handle = handles.insert(Arc::new(section), ALL_ACCESS, false);
        let part = Self::new(handle, 0, len)?;
        Ok((part, handle))
    }

    /// Where the calling process has the bytes.
    ///
    /// # Panics
    ///
    /// Panics when Linux cannot map them, as nothing could be read then.
    pub fn address(&self) -> usize {
        let number = self.section.expect::<Section>().map(Section::number);
        let number = number.unwrap_or_default();
        let find = |known: &[MappedSection]| {
            let mapped = known
                .iter()
                .find(|mapped| mapped.number == number && mapped.len >= self.end);
            mapped.map(|mapped| mapped.start + self.offset)
        };
        let known = MAPPED_SECTIONS
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(address) = find(&known) {
            return address;
        }
        drop(known);
        let mut known = MAPPED_SECTIONS
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        find(&known).unwrap_or_else(|| {
            let (start, len) = self.map().expect("sections can be mapped");
            let _private = Private::enter();
            let is_gone = |mapped: &mut MappedSection| mapped.section.strong_count() == 0;
            for mapped in known.extract_if(.., is_gone) {
                mapped.unmap();
            }
            known.push(MappedSection {
                section: Arc::downgrade(&self.section),
                number,
                start,
                len,
            });
            start + self.offset
        })
    }

    /// A copy of `len` of the bytes, unless they reach beyond the end.
    pub fn bytes(&self, offset: usize, len: usize) -> Option<Vec<u8>> {
        let SectionContents::Data { len: whole, .. } =
            self.section.expect::<Section>().ok()?.contents()
        else {
            return None;
        };
        let end = self.offset.checked_add(offset)?.checked_add(len)?;
        if end as u64 > whole.load(Ordering::Acquire) {
            return None;
        }
        let at = (self.address() + offset) as *const u8;
        let mut bytes = vec![0; len];
        unsafe { bytes.as_mut_ptr().copy_from_nonoverlapping(at, len) };
        Some(bytes)
    }

    fn map(&self) -> Result<(usize, usize), NtStatus> {
        let section = self.section.expect::<Section>()?;
        let SectionContents::Data { file, len } = section.contents() else {
            return Err(NtStatus::INVALID_PARAMETER);
        };
        let len = len.load(Ordering::Acquire) as usize;
        let start = unsafe {
            rustix::mm::mmap(
                std::ptr::null_mut(),
                len,
                rustix::mm::ProtFlags::READ | rustix::mm::ProtFlags::WRITE,
                rustix::mm::MapFlags::SHARED,
                file,
                0,
            )
        };
        start
            .map(|start| (start as usize, len))
            .map_err(|_| NtStatus::NO_MEMORY)
    }
}

/// The address of the calling thread's environment block.
pub fn thread_environment() -> u64 {
    let address: u64;
    unsafe {
        std::arch::asm!(
            "mov {}, gs:[{}]",
            out(reg) address,
            const teb::SELF,
            options(nostack, readonly, preserves_flags),
        );
    }
    address
}

/// The environment block of a thread of this process.
pub fn environment_of(thread: u32) -> Option<u64> {
    Process::current()
        .threads
        .get(thread)
        .map(|found| found.teb)
}

/// The address of the process environment block.
pub fn process_environment() -> u64 {
    Process::current().peb
}

/// The identifier Windows programs know this process by.
pub fn process_id() -> u32 {
    crate::thread::process_identifier() as u32
}

/// Whether this process runs a program the person started, not a part of the
/// system or something working for one.
pub fn is_of_person() -> bool {
    Process::current().is_of_person()
}

/// Whether a handle stands for the calling process.
pub fn is_own_process(handle: Handle) -> Result<bool, NtStatus> {
    Ok(process_of(handle)?.id() == Process::current().id())
}

/// The folder of Linux for what can be made again.
pub fn cache_folder() -> PathBuf {
    Session::current().cache.clone()
}

/// The name of the program of this process, without its folder.
pub fn program_name() -> String {
    let name = Process::current().name();
    let stem = name.rsplit_once('.').map(|(stem, _)| stem.to_owned());
    stem.unwrap_or(name)
}

/// Starts a thread of the program at `routine`.
pub fn start_thread(routine: u64, argument: u64) -> Result<(), NtStatus> {
    let _shared = Private::leave();
    const STACK_LEN: usize = 0x10_0000;
    const COMMITTED: usize = 0x1000;
    let start = crate::thread::Start { routine, argument };
    Process::current()
        .threads
        .spawn(crate::thread::NewThread {
            start,
            stack_reserve: STACK_LEN,
            stack_commit: COMMITTED,
            is_suspended: false,
        })
        .map(drop)
}

/// The clock `QueryPerformanceCounter` tells, in units of 100 ns.
pub fn performance_counter() -> i64 {
    crate::counter::value()
}

/// What the performance counter shows when the monotonic clock of Linux shows
/// `nanoseconds`.
pub fn performance_counter_at(nanoseconds: u64) -> i64 {
    crate::counter::value_at(nanoseconds)
}

/// Sets what `GetLastError` returns on the calling thread, for code of either
/// width.
pub fn set_last_error(error: u32) {
    let wide = thread_environment();
    let _ = User::new(wide + teb::LAST_ERROR as u64).write(error);
    if Width::of_process() == Width::Narrow
        && let Ok(offset) = User::<i32>::new(wide + teb::NARROW_OFFSET as u64).read()
    {
        let narrow = wide.wrapping_add_signed(offset.into());
        let _ = User::new(narrow + narrow_teb::LAST_ERROR as u64).write(error);
    }
}

/// Sets whether the parts of the system end with the last program, for the next
/// one to find a system that just started. Returns what was planned before.
pub fn plan_restart(is_planned: bool) -> bool {
    let restarts = &Session::current().restarts;
    restarts.swap(is_planned, Ordering::Relaxed)
}

pub(crate) fn last_error() -> u32 {
    let at = thread_environment() + teb::LAST_ERROR as u64;
    User::new(at).read().unwrap_or_default()
}

pub use crate::preferences::preferences;

/// The Linux path of a file below `C:\Windows`.
pub fn windows_file(relative: &str) -> PathBuf {
    let path = format!("Windows\\{relative}");
    Session::current().volume.place(&path)
}

/// Where a file of a name with a drive lies outside of Windows.
pub fn host_path(name: &str) -> PathBuf {
    const DRIVES: &str = "\\??\\";
    let session = Session::current();
    let name = name.strip_prefix(DRIVES).unwrap_or(name);
    if name.get(1..3) != Some(":\\") {
        return session.volume.place(name);
    }
    match locate(&Name::absolute(format!("{DRIVES}{name}"))) {
        Ok(Location::Disk { path, .. }) => session.volume.layers().actual(&path).into_owned(),
        _ => session.volume.place(&name[3..]),
    }
}

/// How Windows programs name a file of Linux.
pub fn windows_path(path: &Path) -> String {
    let session = Session::current();
    session.dos_path(&session.volume.layers().known_as(path.to_owned()))
}

/// When a file of Linux was last written, as Windows programs count time.
pub fn written_at(path: &Path) -> std::io::Result<i64> {
    const TICKS_PER_SECOND: i64 = 10_000_000;
    let data = std::fs::metadata(path)?;
    Ok(data.mtime() * TICKS_PER_SECOND + data.mtime_nsec() / 100 + UNIX_EPOCH_IN_TICKS)
}

/// An image below `C:\Windows`, laid out as in memory, to read data from.
pub fn windows_image(relative: &str) -> Option<FlatImage> {
    let bytes = std::fs::read(windows_file(relative))
        .inspect_err(|error| tracing::warn!(relative, "failed to read image: {error}"))
        .ok()?;
    Image::parse(&bytes)
        .and_then(|image| image.flatten())
        .inspect_err(|error| tracing::warn!(relative, "failed to parse image: {error}"))
        .ok()
}

/// The image with the texts of a library below `System32` in the language
/// Windows was installed in.
pub fn translated_image(library: &str) -> Option<FlatImage> {
    const FALLBACK: &str = "en-us";
    let volume = &Session::current().volume;
    let folders = volume
        .layers()
        .entries(&volume.resolve("Windows\\System32"));
    let mut languages: Vec<_> = folders
        .ok()?
        .into_iter()
        .filter_map(|folder| folder.name.into_string().ok())
        .filter(|name| name.contains('-'))
        .map(|name| format!("System32\\{name}\\{library}.mui"))
        .filter(|path| windows_file(path).is_file())
        .collect();
    languages.sort_by_key(|path| path.to_ascii_lowercase().contains(FALLBACK));
    windows_image(languages.first()?)
}

/// The full name of a registry key of the person using the program.
pub fn user_registry_key(relative: &str) -> String {
    format!(
        "\\REGISTRY\\USER\\{}\\{relative}",
        crate::security::Sid::user().to_text()
    )
}

/// A value of the registry.
pub fn registry_value(key: &str, name: &str) -> Option<(u32, Vec<u8>)> {
    let _shared = Private::leave();
    let key = Session::current().registry.open(None, key).ok()?;
    let KeyValue { kind, data, .. } = key.value(name)?;
    Some((kind, data))
}

/// The names of the values of a registry key, with their data.
pub fn registry_values(key: &str) -> Vec<(String, u32, Vec<u8>)> {
    let _shared = Private::leave();
    let Ok(key) = Session::current().registry.open(None, key) else {
        return Vec::new();
    };
    key.values()
        .into_iter()
        .map(|value| (value.name, value.kind, value.data))
        .collect()
}

/// An event only the kernel knows of.
pub fn new_event(is_manual: bool) -> Event {
    Event::new(is_manual, false)
}

/// The last part of the name `OBJECT_ATTRIBUTES` give, empty for none.
pub fn last_component(attributes: User<ObjectAttributes>) -> Result<String, NtStatus> {
    let path = Name::read(attributes)?.path;
    Ok(path.rsplit('\\').next().unwrap_or_default().to_owned())
}

/// The language of the person, by the number of its locale.
pub fn person_language() -> u16 {
    Process::current().nls.person_locale() as u16
}

/// The language of texts that are not Unicode, by the number of its locale.
pub fn system_language() -> u16 {
    Process::current().nls.system_locale() as u16
}

/// The code page of texts that are not Unicode.
pub fn code_page() -> CodePage<'static> {
    Process::current().nls.letters()
}

/// The security identifier of the person, as it lies in memory.
pub fn person_identifier() -> Vec<u8> {
    crate::security::Sid::user().to_bytes()
}

/// An object of the kernel, kept alive by this reference.
#[derive(Clone, Debug)]
pub struct ObjectRef(Arc<Object>);

impl ObjectRef {
    pub(crate) fn from_object(object: Arc<Object>) -> Self {
        Self(object)
    }

    pub(crate) fn object(&self) -> &Arc<Object> {
        &self.0
    }

    /// Whether both are the same object.
    pub fn is(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Makes an object of a subsystem, which Windows calls `kind`.
    pub fn new(kind: &'static str, data: Arc<dyn Any + Send + Sync>) -> Self {
        Self(Arc::new(Object::Foreign(objects::Foreign { kind, data })))
    }

    /// The same with a full name others find it by.
    pub fn new_named(
        kind: &'static str,
        data: Arc<dyn Any + Send + Sync>,
        name: &str,
    ) -> Result<Self, NtStatus> {
        Self::create(kind, data, &Name::absolute(name))
    }

    /// The same with the name `OBJECT_ATTRIBUTES` give, if any.
    pub fn new_at(
        kind: &'static str,
        data: Arc<dyn Any + Send + Sync>,
        attributes: User<ObjectAttributes>,
    ) -> Result<Self, NtStatus> {
        Self::create(kind, data, &Name::read(attributes)?)
    }

    fn create(
        kind: &'static str,
        data: Arc<dyn Any + Send + Sync>,
        name: &Name,
    ) -> Result<Self, NtStatus> {
        let _shared = Private::leave();
        let object = |_| Ok(Object::Foreign(objects::Foreign { kind, data }));
        let (object, _) = Session::current().namespace.create(name, object)?;
        Ok(Self(object))
    }

    /// An event programs may wait for, which resets itself unless that is done
    /// by hand.
    pub fn new_event(is_manual: bool) -> Self {
        let _shared = Private::leave();
        Self(Arc::new(Object::Event(Event::new(is_manual, false))))
    }

    /// The object a full name means.
    pub fn named(name: &str) -> Result<Self, NtStatus> {
        let _shared = Private::leave();
        let name = Name::absolute(name);
        Session::current().namespace.open(&name).map(Self)
    }

    /// The object with the name `OBJECT_ATTRIBUTES` give.
    pub fn named_at(attributes: User<ObjectAttributes>) -> Result<Self, NtStatus> {
        let _shared = Private::leave();
        let name = Name::read(attributes)?;
        Session::current().namespace.open(&name).map(Self)
    }

    /// The process of a number.
    pub fn process(number: u32) -> Result<Self, NtStatus> {
        let process = Session::current().process(number);
        let process = process.ok_or(NtStatus::INVALID_CID)?;
        Ok(Self(Arc::new(Object::Process(process))))
    }

    /// The object a handle of the calling process means.
    pub fn from_handle(handle: Handle) -> Result<Self, NtStatus> {
        let _shared = Private::leave();
        Process::current().handles.get(handle).map(Self)
    }

    /// The data the object was made with, when it is a `T`.
    pub fn downcast<T: Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        self.0.expect_foreign().ok()
    }

    /// The number of the process it is, if it is one.
    pub fn process_id(&self) -> Option<u32> {
        match &*self.0 {
            Object::Process(process) => Some(process.id()),
            _ => None,
        }
    }

    /// Signals the object when it is an event.
    pub fn set_event(&self) -> Result<(), NtStatus> {
        self.0.expect::<Event>()?.set().map(drop)
    }

    /// Takes the signal back when the object is an event.
    pub fn clear_event(&self) -> Result<(), NtStatus> {
        self.0.expect::<Event>()?.reset().map(drop)
    }

    /// Adds one to the count of a semaphore.
    pub fn release_semaphore(&self) -> Result<(), NtStatus> {
        self.0
            .expect::<crate::objects::Semaphore>()?
            .release(1)
            .map(drop)
    }

    /// Hands out a handle of the calling process.
    pub fn open(&self, access: u32) -> Handle {
        let _shared = Private::leave();
        Process::current()
            .handles
            .insert(self.0.clone(), access, false)
    }
}

/// The number of a name all programs share, `GlobalAddAtom`.
pub fn add_global_atom(name: &str) -> Result<u16, NtStatus> {
    Session::current().atoms.add(name)
}

/// The number of a name some program shares, if any does.
pub fn find_global_atom(name: &str) -> Option<u16> {
    let _shared = Private::leave();
    Session::current().atoms.find(name)
}

pub fn close_handle(handle: Handle) -> Result<(), NtStatus> {
    let _shared = Private::leave();
    Process::current().handles.close(handle)
}

/// What a finished operation tells: the words the program gave it.
#[derive(Clone, Copy, Debug)]
pub struct Completion {
    pub key: u64,
    pub context: u64,
}

/// A completion port whose packets a subsystem takes.
#[derive(Debug)]
pub struct CompletionPort(ObjectRef);

impl Default for CompletionPort {
    fn default() -> Self {
        let port = IoCompletion::default();
        Self(ObjectRef(Arc::new(Object::IoCompletion(port))))
    }
}

impl CompletionPort {
    pub fn object(&self) -> &ObjectRef {
        &self.0
    }

    /// Takes what arrived first, if anything did.
    pub fn take(&self) -> Option<Completion> {
        let port = self.0.0.expect::<IoCompletion>().ok()?;
        let taken = port.take(&Session::current().sync, 1, Deadline::PAST);
        let packet = taken.ok()?.pop()?;
        Some(Completion {
            key: packet.key,
            context: packet.context,
        })
    }
}

/// Waits until `event` or one of `objects` is signaled, and returns the index
/// of the object, `objects.len()` for the event, or none when time ran out.
pub fn wait_with_event(
    objects: &[ObjectRef],
    event: &Event,
    deadline: Deadline,
) -> Result<Option<usize>, NtStatus> {
    wait_beside_event(objects, event, deadline, false)
}

/// The same, but a call another thread wants of this one ends it with
/// `STATUS_USER_APC` as the error.
pub fn wait_with_event_alertably(
    objects: &[ObjectRef],
    event: &Event,
    deadline: Deadline,
) -> Result<Option<usize>, NtStatus> {
    wait_beside_event(objects, event, deadline, true)
}

fn wait_beside_event(
    objects: &[ObjectRef],
    event: &Event,
    deadline: Deadline,
    is_alertable: bool,
) -> Result<Option<usize>, NtStatus> {
    let mut waitables = objects
        .iter()
        .map(|object| object.0.waitable())
        .collect::<Result<Vec<_>, _>>()?;
    waitables.push(event.waitable());
    let status = crate::services::wait_for(&waitables, false, deadline, is_alertable)?;
    match status {
        NtStatus::TIMEOUT => return Ok(None),
        NtStatus::USER_APC | NtStatus::ALERTED => return Err(NtStatus::USER_APC),
        _ => {}
    }
    let index = (status.0 % NtStatus::ABANDONED.0) as usize;
    if let Some(object) = objects.get(index) {
        object.0.restore_after_wait()?;
    }
    Ok(Some(index))
}
