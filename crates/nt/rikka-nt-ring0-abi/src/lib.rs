//! What the kernel in ring 0 and the machine around it agree on.
#![no_std]

use core::sync::atomic::AtomicU32;

/// The length of a page.
pub const PAGE_LEN: u64 = 0x1000;

/// Where the kernel is in the address space.
pub const KERNEL_BASE: u64 = 0xffff_f800_0000_0000;

/// The name drivers import the kernel by and look for among the modules.
pub const KERNEL_NAME: &str = "ntoskrnl.exe";

/// Where its file is, as Windows writes paths.
pub const KERNEL_PATH: &str = "\\SystemRoot\\system32\\ntoskrnl.exe";

/// The section of the kernel's file that is made of its [`Export`]s.
pub const EXPORTS_SECTION: &str = "rikka_exports";

/// Where all memory of the machine is in the address space, from its first
/// byte on.
pub const MEMORY_BASE: u64 = 0xffff_a000_0000_0000;

/// Where the page is that Windows shares with everybody.
pub const SHARED_PAGE: u64 = 0xffff_f780_0000_0000;

/// What the entries of the tables of pages are made of.
pub mod page_entry {
    pub const PRESENT: u64 = 1;
    pub const WRITABLE: u64 = 1 << 1;
    pub const LARGE: u64 = 1 << 7;
    pub const GLOBAL: u64 = 1 << 8;
    pub const NOT_EXECUTABLE: u64 = 1 << 63;
    /// The bits that tell the physical address.
    pub const FRAME: u64 = 0x000f_ffff_ffff_f000;
    /// How many bits of an address pick the entry of one table.
    pub const INDEX_BITS: u32 = 9;
    /// The level of the first table, where 0 is that of single pages.
    pub const ROOT_LEVEL: u32 = 3;
}

/// What the kernel may do with its pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PageRights {
    pub writes: bool,
    pub executes: bool,
}

impl PageRights {
    pub const READS: Self = Self {
        writes: false,
        executes: false,
    };

    pub const DATA: Self = Self {
        writes: true,
        executes: false,
    };

    /// The entry of a page of the kernel, without its address.
    #[must_use]
    pub const fn bits(self) -> u64 {
        use page_entry::{GLOBAL, NOT_EXECUTABLE, PRESENT, WRITABLE};
        let writes = if self.writes { WRITABLE } else { 0 };
        let executes = if self.executes { 0 } else { NOT_EXECUTABLE };
        PRESENT | GLOBAL | writes | executes
    }
}

/// How much one entry of a table of a level stands for.
#[must_use]
pub const fn page_span(level: u32) -> u64 {
    PAGE_LEN << (page_entry::INDEX_BITS * level)
}

/// The port a processor writes its number to when its mailbox holds a call.
pub const CALL_PORT: u16 = 0x0520;

/// Selectors of the segments, which Windows has at the same places.
pub mod selector {
    pub const KERNEL_CODE: u16 = 0x10;
    pub const KERNEL_DATA: u16 = 0x18;
    pub const NARROW_USER_CODE: u16 = 0x20;
    pub const USER_DATA: u16 = 0x28;
    pub const USER_CODE: u16 = 0x30;
    pub const TASK: u16 = 0x40;
}

/// A structure both sides hand each other as its bytes.
///
/// # Safety
///
/// The structure is `repr(C)` and has no padding.
pub unsafe trait Flat: Copy {
    /// Its bytes, as the other side sees them.
    fn as_bytes(&self) -> &[u8] {
        let start = core::ptr::from_ref(self).cast();
        unsafe { core::slice::from_raw_parts(start, size_of::<Self>()) }
    }
}

macro_rules! flat {
    ($($name:ident),* $(,)?) => {
        $(unsafe impl Flat for $name {})*
    };
}

flat!(
    Asking,
    Boot,
    Loading,
    Notice,
    ObjectFacts,
    Opening,
    Part,
    ProcessFacts,
    ThreadFacts,
    VolumeFacts,
);

/// The Windows whose files are used, as its registry describes it.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Release {
    pub build: u32,
    pub revision: u32,
    /// Where and when it was built, ended by 0.
    pub lab: [u8; Self::LAB_LEN],
    /// The same with revision and architecture, ended by 0.
    pub extended_lab: [u8; Self::EXTENDED_LAB_LEN],
}

impl Release {
    pub const LAB_LEN: usize = 64;
    pub const EXTENDED_LAB_LEN: usize = 128;

    /// Cuts texts that are too long.
    #[must_use]
    pub fn new(build: u32, revision: u32, lab: &str, extended_lab: &str) -> Self {
        Self {
            build,
            revision,
            lab: ended(lab),
            extended_lab: ended(extended_lab),
        }
    }

    /// The version its files have.
    #[must_use]
    pub fn file_version(&self) -> [u16; 4] {
        const MAJOR: u16 = 10;
        [MAJOR, 0, self.build as u16, self.revision as u16]
    }
}

fn ended<const LEN: usize>(text: &str) -> [u8; LEN] {
    let mut bytes = [0; LEN];
    for (to, letter) in bytes[..LEN - 1].iter_mut().zip(text.bytes()) {
        *to = letter;
    }
    bytes
}

/// What the machine tells the kernel when it starts.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Boot {
    /// How much memory there is.
    pub memory_len: u64,
    /// The physical address from which on memory is unused.
    pub free_from: u64,
    /// The physical address of the mailboxes, one for each processor.
    pub mailboxes: u64,
    pub processor_count: u64,
    /// The physical address of the [`Order`]s.
    pub orders: u64,
    /// How far the time stamp counter goes in a millisecond.
    pub counter_rate: u64,
    /// The time since the start of the system, in units of 100 ns.
    pub interrupt_time: u64,
    /// The time since 1601, in units of 100 ns.
    pub system_time: u64,
    pub release: Release,
}

/// Where a processor puts what it asks of the machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C, align(64))]
pub struct Mailbox {
    /// A [`Call`].
    pub call: u64,
    pub arguments: [u64; 6],
    /// What came of it.
    pub result: u64,
}

/// What a processor asks of the machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Call {
    /// Writes a text, given by its physical address and length, to the log.
    Print = 1,
    /// Tells that the kernel is ready.
    Ready = 2,
    /// Ends the machine because of an error, given by the code of the stop and
    /// its four parameters.
    Stop = 3,
    /// Tells that an order, given by its number, is done. Its second argument
    /// follows, by which whoever posted it knows it.
    Answered = 4,
    /// Asks for a [`Service`], given by its number and followed by what it needs.
    /// Its result is a status, and what came of it is the first argument.
    Serve = 5,
    /// Tells that what a program asked, given by the cookie of its [`Asking`],
    /// is done, with its status and how much was moved.
    Completed = 6,
    /// Calls a function of [`SYSTEM_CALLS`], given by its index, the address of
    /// its arguments and that of a [`SystemCall`], for a process and a thread,
    /// given by their ids. The result is its status or [`SYSTEM_CALL_WAITS`].
    System = 7,
    /// Asks for a [`Service`] that takes a while, given by its number, three of
    /// what it needs and the address of a [`SystemCall`], which
    /// [`OrderKind::Finish`] then ends.
    ServeLater = 8,
}

impl Call {
    /// The call of a number.
    #[must_use]
    pub fn of(number: u64) -> Option<Self> {
        [
            Self::Print,
            Self::Ready,
            Self::Stop,
            Self::Answered,
            Self::Serve,
            Self::Completed,
            Self::System,
            Self::ServeLater,
        ]
        .into_iter()
        .find(|call| *call as u64 == number)
    }
}

/// A function or variable the kernel has for drivers.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Export {
    pub name: *const u8,
    pub name_len: usize,
    pub address: *const (),
}

unsafe impl Sync for Export {}

/// The length of an [`Export`].
pub const EXPORT_LEN: usize = 24;

const _: () = assert!(size_of::<Export>() == EXPORT_LEN);

/// The interrupt that tells of orders.
pub const ORDER_VECTOR: u8 = 0x51;

/// How many orders there may be at once.
pub const ORDER_COUNT: usize = 64;

/// What the states of an order are.
pub mod order_state {
    pub const FREE: u32 = 0;
    pub const ASKED: u32 = 1;
    pub const SEEN: u32 = 2;
    pub const TAKEN: u32 = 3;
    pub const DONE: u32 = 4;
}

/// What the machine asks of the kernel.
#[derive(Debug, Default)]
#[repr(C, align(64))]
pub struct Order {
    /// One of [`order_state`].
    pub state: AtomicU32,
    /// An [`OrderKind`].
    pub kind: u32,
    pub arguments: [u64; 3],
    /// How it went, as Windows tells it.
    pub status: u32,
    /// What came of it.
    pub result: u64,
}

/// What can be ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum OrderKind {
    /// Makes memory of a length in bytes, and tells its address.
    Reserve = 1,
    /// Gives memory back by its address.
    Release = 2,
    /// Starts a driver by the address of its [`Loading`], and tells the address
    /// of its object.
    Load = 3,
    /// Ends a driver by the address of its object.
    Unload = 4,
    /// Opens a device by the address of an [`Opening`], and tells the address of
    /// its file.
    Open = 5,
    /// Closes a file by its address.
    Close = 6,
    /// Asks something of a file by the address of an [`Asking`], and is done
    /// when the driver has returned, though what was asked may not be.
    Ask = 7,
    /// Cancels what was asked of a file, by its address and the cookie.
    Cancel = 8,
    /// Tells that a system call, given by the address of its [`SystemCall`], is
    /// done, with its status as the third argument.
    Finish = 9,
    /// Tells of a [`Notice`], given by its address, and tells what drivers make
    /// of it.
    Tell = 10,
    /// Forgets the pages a process has in a range, given by its address and
    /// length, after they are gone or have other rights.
    ForgetPages = 11,
    /// Gives a driver a device: the driver, the device or 0 for a new one of
    /// the root, and the place of the address and the length of its name.
    AddDevice = 12,
    /// Tells where the numbered locks are: the first of [`NUMBERED_LOCKS`],
    /// one to a line of the cache.
    PlaceLocks = 13,
    /// Tells how letters are written, by the place of the address and the length
    /// of three `.nls` files: the code page of the system, the one of consoles,
    /// and the capitals.
    PlaceLetters = 14,
    /// Takes a device from its driver, by the address and the length of its name.
    RemoveDevice = 15,
    /// Offers sockets to drivers in the name of `afd.sys`, by the address of
    /// three pieces of code in it: [`SOCKETS_ATTACH_AT`], [`SOCKETS_DETACH_AT`]
    /// and [`SOCKETS_REGISTER_AT`].
    OfferSockets = 16,
}

impl OrderKind {
    /// The kind of a number.
    #[must_use]
    pub fn of(number: u32) -> Option<Self> {
        [
            Self::Reserve,
            Self::Release,
            Self::Load,
            Self::Unload,
            Self::Open,
            Self::Close,
            Self::Ask,
            Self::Cancel,
            Self::Finish,
            Self::Tell,
            Self::ForgetPages,
            Self::AddDevice,
            Self::PlaceLocks,
            Self::PlaceLetters,
            Self::RemoveDevice,
            Self::OfferSockets,
        ]
        .into_iter()
        .find(|kind| *kind as u32 == number)
    }
}

/// Where `afd.sys` leads what attaches to sockets to the kernel.
pub const SOCKETS_ATTACH_AT: u64 = 0;
/// Where it leads what detaches from them.
pub const SOCKETS_DETACH_AT: u64 = 12;
/// Where it calls the routine that registers what provides an interface.
pub const SOCKETS_REGISTER_AT: u64 = 24;

/// A driver that lies in memory with its imports resolved.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Loading {
    pub base: u64,
    pub len: u64,
    /// Where it starts, or 0.
    pub entry: u64,
    /// A [`LoadingKind`].
    pub kind: u64,
    /// The name of its object and that of its key in the registry, each the
    /// address and the length in bytes of a text in UTF-16.
    pub name: [u64; 2],
    pub key: [u64; 2],
    /// The path of its file, as Windows writes it.
    pub path: [u64; 2],
    /// The address and number of its [`Part`]s.
    pub parts: [u64; 2],
}

/// What is to be done with a driver in memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum LoadingKind {
    /// It gets an object, and is started.
    Driver = 0,
    /// It only serves other drivers, and becomes ready to be called.
    Library = 1,
    /// It is such a library, and `entry` is called to prepare it.
    Preparation = 2,
    /// It is such a library, and a driver of its own that Windows starts first.
    Service = 3,
}

/// Pages of a driver with rights of their own.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Part {
    pub address: u64,
    pub len: u64,
    pub writes: u64,
    pub executes: u64,
}

/// What the kernel leaves to the system around it. Texts are given by their
/// address and length in bytes, in UTF-16.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum Service {
    /// Makes a device, given by its address after the text, known under a name.
    NameDevice = 1,
    /// Forgets the name of a device, given by its address.
    ForgetDevice = 2,
    /// Finds the address of the device of a name.
    FindDevice = 3,
    /// Makes a name, the first text, stand for another.
    Link = 4,
    /// Forgets such a name.
    Unlink = 5,
    /// Writes the [`ProcessFacts`] of a process, given by its id, to an address.
    DescribeProcess = 6,
    /// Writes the [`ThreadFacts`] of a thread, given by its id, to an address.
    DescribeThread = 7,
    /// Brings a page of a process, given by its id and the address, either
    /// into an empty page, given by its physical address, or by telling where
    /// it is. The last tells whether it is to be written to. The result is a
    /// physical address with [`program_page`] in its low bits.
    BringPage = 8,
    /// Has a process, given by its id, keep a range of its memory where the
    /// kernel reaches it. This takes a while.
    ShareMemory = 9,
    /// Keeps a shared page of a process from being used for anything else, and
    /// tells its physical address. The third tells whether it is to be written
    /// to.
    HoldPage = 10,
    /// Undoes this, given the physical address.
    LetGoOfPage = 11,
    /// Maps pages of the kernel, given by the address of their physical
    /// addresses and how many there are, into a process, given first, and tells
    /// where. This takes a while.
    MapIntoProcess = 12,
    /// Undoes this, given the process and the address. This takes a while.
    UnmapFromProcess = 13,
    /// Tells which [`NoticeKind`]s drivers want, one bit for each.
    WantNotices = 14,
    /// Has a thread, given by its id, call a routine, given with the address of
    /// its three arguments.
    CallProgram = 15,
    /// Makes the handle of a process, given by its id, one of the kernel, and
    /// writes the [`ObjectFacts`] to an address. The third is a wanted access.
    BringHandle = 16,
    /// Reads the configuration space of a device on the PCI bus, given by its
    /// place (bus, device and function), to an address. The third is the offset
    /// and the fourth the length.
    ReadBus = 17,
    /// Tells the root folder of a volume and more, by [`VolumeFacts`] at an
    /// address, given the number of the volume.
    DescribeVolume = 19,
    /// Waits for objects of the system, given by the address and number of
    /// handles and whether for all of them. This takes a while.
    WaitForHandles = 20,
    /// Makes a handle for a process, given by its id or 0 for the kernel. What it
    /// stands for is an [`ObjectKind`] and an id, or for other kinds a handle of
    /// the kernel. The last is the access.
    HandToProcess = 21,
    /// Makes a section, given by its handle, part of the memory of the machine,
    /// as long as the word at an address tells, and tells the physical address.
    /// This takes a while.
    ShareSection = 22,
    /// Undoes this, given the physical address. This takes a while.
    UnshareSection = 23,
    /// Writes the [`TracedEvent`] at the first argument to the sessions of event
    /// tracing that want it.
    WriteTrace = 24,
    /// Tells programs which version the seeds of random numbers have.
    SetSeedVersion = 25,
    /// Finds what drives the [`FoundDevice`] at the first argument and starts
    /// it. The answer is 0 if nothing does.
    DeviceFound = 26,
    /// Forgets the device whose name is at the first argument.
    DeviceGone = 27,
    /// Tells programs of the [`InterfaceChange`] at the first argument.
    InterfaceChanged = 28,
    /// Folds the letters of the domain name at an address, given with how many
    /// there are, and writes the result to another. The last has the room there
    /// in its low half and the flags of the routines of Windows in its high one.
    /// The result is how many letters it takes.
    PrepareDomain = 29,
    /// Decodes a domain name in the same way.
    DecodeDomain = 30,
}

/// Added to handles of the kernel, so that they are not taken for those of a
/// process. Handles from here on stand for objects outside the machine.
pub const SYSTEM_HANDLES: u64 = 0xffff_ffff_c000_0000;

/// What the low bits of a page that was brought tell.
pub mod program_page {
    /// The kernel sees the page itself and not a copy.
    pub const IS_SHARED: u64 = 1;
    /// The process may write to it.
    pub const WRITES: u64 = 2;
}

/// The status of a page that is to be shared first.
pub const MUST_SHARE: u32 = 0xe052_4b01;

/// The length of a path in [`ProcessFacts`], in letters of UTF-16.
pub const PATH_ROOM: usize = 520;

/// What is known of a process.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct ProcessFacts {
    pub parent: u64,
    pub session: u64,
    /// When it began, in units of 100 ns since 1601.
    pub created: u64,
    pub peb: u64,
    /// The block of its 32-bit half, or 0.
    pub narrow_peb: u64,
    pub image_base: u64,
    /// A number no other process has had.
    pub sequence: u64,
    pub path_len: u64,
    /// The name of its file, shortened to what fits.
    pub name: [u8; 16],
    /// The path of its file from the device on.
    pub path: [u16; PATH_ROOM],
}

/// What is known of a thread.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct ThreadFacts {
    pub process: u64,
    pub teb: u64,
    pub created: u64,
    pub start: u64,
}

/// Kinds of objects of the system drivers get to by handles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum ObjectKind {
    Other = 0,
    Process = 1,
    Thread = 2,
    Event = 3,
    Semaphore = 4,
    Mutant = 5,
    File = 6,
    Section = 7,
    Key = 8,
    Token = 9,
    /// A file of a device of a driver.
    DriverFile = 10,
    Timer = 11,
    Job = 12,
    Completion = 13,
}

/// What is known of an object a handle stands for.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct ObjectFacts {
    /// An [`ObjectKind`].
    pub kind: u64,
    /// The handle of the kernel, or 0 for processes, threads and files of
    /// drivers.
    pub handle: u64,
    /// The id of a process or thread, the address of a file of a driver, or a
    /// number that tells other objects apart.
    pub id: u64,
    pub access: u64,
    /// The kind of an event: 0 stays signalled, 1 wakes one.
    pub detail: u64,
    pub name_len: u64,
    /// Its name or path.
    pub name: [u16; PATH_ROOM],
}

/// What is known of a volume.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct VolumeFacts {
    /// The letter of its drive.
    pub letter: u64,
    pub serial: u64,
    pub name_len: u64,
    /// The name of its device.
    pub name: [u16; 64],
}

/// Kinds of what drivers can be told of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u64)]
pub enum NoticeKind {
    /// A process begins. `subject` is its id, that of its parent and whether
    /// its image has a name, followed by its path and its command line as texts.
    ProcessBegins = 0,
    /// A process has ended: its id and its status.
    ProcessEnds = 1,
    /// A thread begins: the ids of its process and its own.
    ThreadBegins = 2,
    /// A thread has ended: the ids and its status.
    ThreadEnds = 3,
    /// An image is mapped: the id of the process, the base and the length,
    /// followed by its path.
    ImageMapped = 4,
    /// A handle is asked for: the operation (1 opens, 2 duplicates), whether the
    /// object is a thread, its id, the access, and for duplicates the ids of
    /// the processes the handle comes from and goes to. The result is the access
    /// that is left.
    HandleAsked = 5,
    /// A handle was made: like before, with its status and access.
    HandleMade = 6,
    /// Something is asked of the registry: a number Windows gives it, a kind of
    /// value and the length of what `data` points to, followed by the path of
    /// the key and the name of the value or of the key below.
    Registry = 7,
    /// A file is to be opened: the access, the sharing, the options with the
    /// disposition in their highest byte and the attributes, followed by its
    /// path from the device on. The result is a status.
    FileAsked = 8,
    /// Windows is about to end.
    SystemEnds = 9,
    /// The computer changed between mains and battery, or the charge of its
    /// battery changed.
    PowerChanged = 10,
    /// A program does something with an open file filters know.
    FileUsed = 11,
    /// A file filters know is closed.
    FileClosed = 12,
}

/// Which operations on files filters want to hear of, next to the bits of the
/// notices.
pub mod wanted_file {
    /// How far the bit of `IRP_MJ_CREATE` is shifted.
    pub const MAJOR_SHIFT: u32 = 32;
    /// Making a section of a file.
    pub const SECTIONS: u64 = 1 << 63;
}

/// The number that stands for making a section where the number of an
/// operation is meant.
pub const SECTION_MAJOR: u64 = 0xff;

/// The numbers Windows gives what is asked of the registry.
pub mod registry_deed {
    pub const DELETE_KEY: u64 = 0;
    pub const SET_VALUE: u64 = 1;
    pub const DELETE_VALUE: u64 = 2;
    pub const RENAME_KEY: u64 = 4;
    pub const ENUMERATE_KEY: u64 = 5;
    pub const ENUMERATE_VALUE: u64 = 6;
    pub const QUERY_KEY: u64 = 7;
    pub const QUERY_VALUE: u64 = 8;
    pub const CREATE_KEY: u64 = 26;
    pub const OPEN_KEY: u64 = 28;
}

impl NoticeKind {
    /// The kind of a number.
    #[must_use]
    pub fn of(number: u64) -> Option<Self> {
        [
            Self::ProcessBegins,
            Self::ProcessEnds,
            Self::ThreadBegins,
            Self::ThreadEnds,
            Self::ImageMapped,
            Self::HandleAsked,
            Self::HandleMade,
            Self::Registry,
            Self::FileAsked,
            Self::SystemEnds,
            Self::PowerChanged,
            Self::FileUsed,
            Self::FileClosed,
        ]
        .into_iter()
        .find(|kind| *kind as u64 == number)
    }

    /// Its bit in what is wanted.
    #[must_use]
    pub const fn bit(self) -> u64 {
        1 << self as u64
    }
}

/// Something that happens in the system and that drivers can be told of.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Notice {
    /// A [`NoticeKind`].
    pub kind: u64,
    /// Whose doing it is.
    pub process: u64,
    pub thread: u64,
    pub subject: [u64; 6],
    /// Texts by address and length in bytes.
    pub texts: [[u64; 2]; 2],
    /// More bytes by address.
    pub data: u64,
}

/// A device a bus driver found.
///
/// Texts are the address and the length in bytes.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct FoundDevice {
    pub device: u64,
    pub id: [u64; 2],
    pub parent: [u64; 2],
    pub hardware: [u64; 2],
    pub compatible: [u64; 2],
}

/// An interface of a device that is there from now on, or no longer.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct InterfaceChange {
    pub id: [u64; 2],
    pub link: [u64; 2],
    pub class: [u64; 2],
    pub is_enabled: u64,
}

/// How many numbered locks there are.
pub const NUMBERED_LOCKS: usize = 17;

/// How far one numbered lock is from the next.
pub const NUMBERED_LOCK_STEP: u64 = 64;

/// The length of `EVENT_HEADER`.
pub const TRACE_HEAD_LEN: usize = 0x50;

/// An event a driver writes to event tracing.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct TracedEvent {
    /// The handle the provider got when it registered.
    pub provider: u64,
    pub process: u64,
    pub thread: u64,
    /// Where the `EVENT_HEADER` is.
    pub head: u64,
    /// Where the related activity is, or 0.
    pub related: u64,
    /// Where the `EVENT_DATA_DESCRIPTOR`s are.
    pub pieces: u64,
    pub count: u64,
}

impl Service {
    /// The service of a number.
    #[must_use]
    pub fn of(number: u64) -> Option<Self> {
        [
            Self::NameDevice,
            Self::ForgetDevice,
            Self::FindDevice,
            Self::Link,
            Self::Unlink,
            Self::DescribeProcess,
            Self::DescribeThread,
            Self::BringPage,
            Self::ShareMemory,
            Self::HoldPage,
            Self::LetGoOfPage,
            Self::MapIntoProcess,
            Self::UnmapFromProcess,
            Self::WantNotices,
            Self::CallProgram,
            Self::BringHandle,
            Self::ReadBus,
            Self::DescribeVolume,
            Self::WaitForHandles,
            Self::HandToProcess,
            Self::ShareSection,
            Self::UnshareSection,
            Self::WriteTrace,
            Self::SetSeedVersion,
            Self::DeviceFound,
            Self::DeviceGone,
            Self::InterfaceChanged,
            Self::PrepareDomain,
            Self::DecodeDomain,
        ]
        .into_iter()
        .find(|service| *service as u64 == number)
    }
}

/// How a program opens a device.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Opening {
    pub device: u64,
    /// What follows the name of the device, by address and length in bytes.
    pub name: [u64; 2],
    pub access: u64,
    pub sharing: u64,
    /// The options in the low 24 bits and the disposition above them.
    pub options: u64,
    pub is_synchronous: u64,
    pub process: u64,
    pub thread: u64,
    /// The extended attributes, as Windows lists them, by address and length.
    pub attributes: [u64; 2],
}

/// What a program asks of an open device.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Asking {
    pub file: u64,
    /// The number of the operation.
    pub major: u64,
    /// The code of a control operation.
    pub code: u64,
    /// Where the input was copied to. It has room for the output, too.
    pub input: u64,
    pub input_len: u64,
    /// Where the output is to go, or what is written comes from, when it is not
    /// to go through the input.
    pub output: u64,
    pub output_len: u64,
    /// The addresses the program gave.
    pub raw_input: u64,
    pub raw_output: u64,
    pub offset: u64,
    pub cookie: u64,
    pub process: u64,
    pub thread: u64,
}

/// The functions of the system drivers call by the names of its system calls.
pub const SYSTEM_CALLS: &[&str] = &[
    "ZwAccessCheck",
    "ZwAccessCheckAndAuditAlarm",
    "ZwAdjustPrivilegesToken",
    "ZwAlertThread",
    "ZwAllocateLocallyUniqueId",
    "ZwAllocateReserveObject",
    "ZwAllocateVirtualMemory",
    "ZwAllocateVirtualMemoryEx",
    "ZwAlpcAcceptConnectPort",
    "ZwAlpcCancelMessage",
    "ZwAlpcConnectPort",
    "ZwAlpcCreatePort",
    "ZwAlpcCreateResourceReserve",
    "ZwAlpcDeleteResourceReserve",
    "ZwAlpcDisconnectPort",
    "ZwAlpcOpenSenderProcess",
    "ZwAlpcOpenSenderThread",
    "ZwAlpcQueryInformation",
    "ZwAlpcQueryInformationMessage",
    "ZwAlpcSendWaitReceivePort",
    "ZwAlpcSetInformation",
    "ZwAssignProcessToJobObject",
    "ZwAssociateWaitCompletionPacket",
    "ZwCancelIoFile",
    "ZwCancelIoFileEx",
    "ZwCancelTimer",
    "ZwCancelWaitCompletionPacket",
    "ZwClearEvent",
    "ZwClose",
    "ZwCloseObjectAuditAlarm",
    "ZwCommitRegistryTransaction",
    "ZwCommitTransaction",
    "ZwCompareTokens",
    "ZwConnectPort",
    "ZwCreateDirectoryObject",
    "ZwCreateEvent",
    "ZwCreateFile",
    "ZwCreateIoCompletion",
    "ZwCreateJobObject",
    "ZwCreateKey",
    "ZwCreateKeyTransacted",
    "ZwCreateMutant",
    "ZwCreateRegistryTransaction",
    "ZwCreateSection",
    "ZwCreateSectionEx",
    "ZwCreateSemaphore",
    "ZwCreateSymbolicLinkObject",
    "ZwCreateTimer",
    "ZwCreateTransaction",
    "ZwCreateWaitCompletionPacket",
    "ZwCreateWnfStateName",
    "ZwDelayExecution",
    "ZwDeleteFile",
    "ZwDeleteKey",
    "ZwDeleteValueKey",
    "ZwDeleteWnfStateData",
    "ZwDeleteWnfStateName",
    "ZwDeviceIoControlFile",
    "ZwDisplayString",
    "ZwDuplicateObject",
    "ZwDuplicateToken",
    "ZwEnumerateKey",
    "ZwEnumerateValueKey",
    "ZwFlushBuffersFile",
    "ZwFlushBuffersFileEx",
    "ZwFlushInstructionCache",
    "ZwFlushKey",
    "ZwFlushVirtualMemory",
    "ZwFreeVirtualMemory",
    "ZwFsControlFile",
    "ZwGetContextThread",
    "ZwGetNextProcess",
    "ZwGetNextThread",
    "ZwImpersonateAnonymousToken",
    "ZwInitiatePowerAction",
    "ZwIsProcessInJob",
    "ZwLoadDriver",
    "ZwLoadKey",
    "ZwLoadKeyEx",
    "ZwLockFile",
    "ZwLockVirtualMemory",
    "ZwMakeTemporaryObject",
    "ZwMapViewOfSection",
    "ZwMapViewOfSectionEx",
    "ZwNotifyChangeDirectoryFile",
    "ZwNotifyChangeDirectoryFileEx",
    "ZwNotifyChangeKey",
    "ZwNotifyChangeSession",
    "ZwOpenDirectoryObject",
    "ZwOpenEvent",
    "ZwOpenFile",
    "ZwOpenJobObject",
    "ZwOpenKey",
    "ZwOpenKeyEx",
    "ZwOpenKeyTransacted",
    "ZwOpenKeyTransactedEx",
    "ZwOpenMutant",
    "ZwOpenProcess",
    "ZwOpenProcessToken",
    "ZwOpenProcessTokenEx",
    "ZwOpenRegistryTransaction",
    "ZwOpenSection",
    "ZwOpenSemaphore",
    "ZwOpenSession",
    "ZwOpenSymbolicLinkObject",
    "ZwOpenThread",
    "ZwOpenThreadToken",
    "ZwOpenThreadTokenEx",
    "ZwOpenTimer",
    "ZwPowerInformation",
    "ZwProtectVirtualMemory",
    "ZwPulseEvent",
    "ZwQueryDefaultLocale",
    "ZwQueryDefaultUILanguage",
    "ZwQueryDirectoryFile",
    "ZwQueryDirectoryFileEx",
    "ZwQueryDirectoryObject",
    "ZwQueryEaFile",
    "ZwQueryEvent",
    "ZwQueryFullAttributesFile",
    "ZwQueryInformationByName",
    "ZwQueryInformationFile",
    "ZwQueryInformationJobObject",
    "ZwQueryInformationProcess",
    "ZwQueryInformationThread",
    "ZwQueryInformationToken",
    "ZwQueryInstallUILanguage",
    "ZwQueryKey",
    "ZwQueryLicenseValue",
    "ZwQueryMutant",
    "ZwQueryObject",
    "ZwQuerySection",
    "ZwQuerySecurityObject",
    "ZwQuerySecurityPolicy",
    "ZwQuerySemaphore",
    "ZwQuerySymbolicLinkObject",
    "ZwQuerySystemEnvironmentValueEx",
    "ZwQuerySystemInformation",
    "ZwQuerySystemInformationEx",
    "ZwQuerySystemTime",
    "ZwQueryTimerResolution",
    "ZwQueryValueKey",
    "ZwQueryVirtualMemory",
    "ZwQueryVolumeInformationFile",
    "ZwQueryWnfStateData",
    "ZwQueryWnfStateNameInformation",
    "ZwReadFile",
    "ZwReadVirtualMemory",
    "ZwReleaseMutant",
    "ZwReleaseSemaphore",
    "ZwRemoveIoCompletion",
    "ZwRemoveIoCompletionEx",
    "ZwRenameKey",
    "ZwRequestWaitReplyPort",
    "ZwResetEvent",
    "ZwResetWriteWatch",
    "ZwRestoreKey",
    "ZwResumeProcess",
    "ZwResumeThread",
    "ZwRollbackRegistryTransaction",
    "ZwRollbackTransaction",
    "ZwSaveKey",
    "ZwSaveKeyEx",
    "ZwSetContextThread",
    "ZwSetEaFile",
    "ZwSetEvent",
    "ZwSetInformationFile",
    "ZwSetInformationJobObject",
    "ZwSetInformationKey",
    "ZwSetInformationObject",
    "ZwSetInformationProcess",
    "ZwSetInformationThread",
    "ZwSetInformationToken",
    "ZwSetInformationVirtualMemory",
    "ZwSetIoCompletion",
    "ZwSetIoCompletionEx",
    "ZwSetSecurityObject",
    "ZwSetSystemInformation",
    "ZwSetSystemTime",
    "ZwSetTimer",
    "ZwSetTimerEx",
    "ZwSetTimerResolution",
    "ZwSetValueKey",
    "ZwSetVolumeInformationFile",
    "ZwSuspendProcess",
    "ZwSuspendThread",
    "ZwSystemDebugControl",
    "ZwTerminateJobObject",
    "ZwTerminateProcess",
    "ZwTerminateThread",
    "ZwTraceControl",
    "ZwTraceEvent",
    "ZwUnloadDriver",
    "ZwUnloadKey",
    "ZwUnloadKey2",
    "ZwUnloadKeyEx",
    "ZwUnlockFile",
    "ZwUnlockVirtualMemory",
    "ZwUnmapViewOfSection",
    "ZwUpdateWnfStateData",
    "ZwWaitForMultipleObjects",
    "ZwWaitForSingleObject",
    "ZwWriteFile",
    "ZwWriteVirtualMemory",
];

/// What tells that a system call goes on and [`OrderKind::Finish`] follows.
pub const SYSTEM_CALL_WAITS: u64 = 1 << 32;

/// A system call somebody waits for.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct SystemCall {
    /// An event of Windows.
    pub event: [u64; 3],
    pub status: u64,
    /// What came of a [`Service`].
    pub result: u64,
}

/// Where the result is in a [`SystemCall`].
pub const RESULT_AT: u64 = 32;
