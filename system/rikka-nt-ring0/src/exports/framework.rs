use core::arch::naked_asm;
use core::mem::size_of;
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicI32, AtomicU64, Ordering};

use rikka_nt_executive::{Letter, Tag, Unit, Widener, format};

use crate::dispatcher::{self, Header, Timer, kind};
use crate::driver::{self, Driver, UnicodeString};
use crate::level::{self, Level, Spin};
use crate::list;
use crate::list::ListEntry;
use crate::panic::stop;
use crate::status::{
    INSUFFICIENT_RESOURCES, OBJECT_NAME_COLLISION, OBJECT_NAME_NOT_FOUND, PENDING, SUCCESS,
};
use crate::thread::Thread;
use crate::{deferred, gate, memory, nls, object, processor, time};

const TAG: Tag = Tag(u32::from_le_bytes(*b"Frmw"));
const DELETE_PENDING: u32 = 0xc000_0056;
const UNSUCCESSFUL: u32 = 0xc000_0001;
const OBJECT_NAME_INVALID: u32 = 0xc000_0033;

#[repr(C)]
pub(super) struct RemoveLock {
    is_removed: u8,
    reserved: [u8; 3],
    count: AtomicI32,
    event: [u64; 3],
}

impl RemoveLock {
    unsafe fn event(this: *mut Self) -> *mut Header {
        unsafe { (&raw mut (*this).event).cast() }
    }

    unsafe fn give_up(this: *mut Self) {
        unsafe {
            if (*this).count.fetch_sub(1, Ordering::AcqRel) == 1 {
                dispatcher::set_signal(Self::event(this), 1);
            }
        }
    }
}

pub(super) unsafe extern "win64" fn begin_remove_lock(
    lock: *mut RemoveLock,
    _tag: u32,
    _minutes: u32,
    _most: u32,
    _len: u32,
) {
    unsafe {
        (*lock).is_removed = 0;
        (*lock).count = AtomicI32::new(1);
        Header::begin(RemoveLock::event(lock), kind::SYNCHRONIZATION_EVENT, 0);
    }
}

pub(super) unsafe extern "win64" fn acquire_remove_lock(
    lock: *mut RemoveLock,
    _tag: u64,
    _file: *const u8,
    _line: u32,
    _len: u32,
) -> u32 {
    unsafe {
        (*lock).count.fetch_add(1, Ordering::AcqRel);
        if (&raw const (*lock).is_removed).read_volatile() == 0 {
            return SUCCESS;
        }
        RemoveLock::give_up(lock);
    }
    DELETE_PENDING
}

pub(super) unsafe extern "win64" fn release_remove_lock(
    lock: *mut RemoveLock,
    _tag: u64,
    _len: u32,
) {
    unsafe { RemoveLock::give_up(lock) };
}

pub(super) unsafe extern "win64" fn release_remove_lock_and_wait(
    lock: *mut RemoveLock,
    _tag: u64,
    _len: u32,
) {
    unsafe {
        (&raw mut (*lock).is_removed).write_volatile(1);
        RemoveLock::give_up(lock);
        if (*lock).count.fetch_sub(1, Ordering::AcqRel) > 1 {
            dispatcher::wait(&[RemoveLock::event(lock)], false, ptr::null_mut(), None);
        }
    }
}

type OnceRoutine = unsafe extern "win64" fn(*mut AtomicU64, *mut u8, *mut *mut u8) -> u32;

mod once {
    pub(super) const RUNS: u64 = 1;
    pub(super) const IS_DONE: u64 = 2;
    pub(super) const STATE: u64 = 3;
}

pub(super) unsafe extern "win64" fn begin_once(
    once: *mut AtomicU64,
    flags: u32,
    context: *mut *mut u8,
) -> u32 {
    const ONLY_CHECKS: u32 = 1;
    let state = unsafe { &*once };
    loop {
        let known = state.load(Ordering::Acquire);
        if known & once::STATE == once::IS_DONE {
            if let Some(context) = unsafe { context.as_mut() } {
                *context = (known & !once::STATE) as *mut u8;
            }
            return SUCCESS;
        }
        if flags & ONLY_CHECKS != 0 {
            return UNSUCCESSFUL;
        }
        let claimed = state.compare_exchange(0, once::RUNS, Ordering::AcqRel, Ordering::Acquire);
        if claimed.is_ok() {
            return PENDING;
        }
        gate::wait_while(once as u64, || state.load(Ordering::Acquire) == once::RUNS);
    }
}

fn settle_once(state: &AtomicU64, after: u64) -> u32 {
    let ended = state.compare_exchange(once::RUNS, after, Ordering::AcqRel, Ordering::Relaxed);
    gate::open(ptr::from_ref(state) as u64);
    ended.map_or(UNSUCCESSFUL, |_| SUCCESS)
}

pub(super) unsafe extern "win64" fn end_once(
    once: *mut AtomicU64,
    flags: u32,
    context: u64,
) -> u32 {
    const HAS_FAILED: u32 = 4;
    let after = if flags & HAS_FAILED != 0 {
        0
    } else {
        context | once::IS_DONE
    };
    settle_once(unsafe { &*once }, after)
}

pub(super) unsafe extern "win64" fn run_once(
    once: *mut AtomicU64,
    routine: OnceRoutine,
    parameter: *mut u8,
    context: *mut *mut u8,
) -> u32 {
    unsafe {
        let begun = begin_once(once, 0, context);
        if begun != PENDING {
            return begun;
        }
        let mut made = ptr::null_mut();
        if routine(once, parameter, &raw mut made) == 0 {
            settle_once(&*once, 0);
            return UNSUCCESSFUL;
        }
        if let Some(context) = context.as_mut() {
            *context = made;
        }
        settle_once(&*once, made as u64 | once::IS_DONE)
    }
}

#[repr(C, align(16))]
struct Extension {
    next: *mut Extension,
    id: u64,
}

static EXTENSIONS: Spin<()> = Spin::new(());

unsafe fn find_extension(driver: *mut Driver, id: u64) -> *mut Extension {
    unsafe {
        let mut at = Driver::extensions(driver).cast::<*mut Extension>().read();
        while !at.is_null() && (*at).id != id {
            at = (*at).next;
        }
        at
    }
}

pub(super) unsafe extern "win64" fn allocate_extension(
    driver: *mut Driver,
    id: u64,
    len: u32,
    to: *mut *mut u8,
) -> u32 {
    let whole = size_of::<Extension>() + len as usize;
    unsafe {
        to.write(ptr::null_mut());
        let Some(made) = memory::take(whole, TAG) else {
            return INSUFFICIENT_RESOURCES;
        };
        made.write_bytes(0, whole);
        let extension = made.cast::<Extension>().as_ptr();
        let _extensions = EXTENSIONS.lock();
        if !find_extension(driver, id).is_null() {
            memory::give_back(made);
            return OBJECT_NAME_COLLISION;
        }
        let head = Driver::extensions(driver).cast::<*mut Extension>();
        extension.write(Extension {
            next: head.read(),
            id,
        });
        head.write(extension);
        to.write(extension.add(1).cast());
    }
    SUCCESS
}

pub(super) unsafe extern "win64" fn extension_of(driver: *mut Driver, id: u64) -> *mut u8 {
    let _extensions = EXTENSIONS.lock();
    unsafe {
        let found = find_extension(driver, id);
        if found.is_null() {
            return ptr::null_mut();
        }
        found.add(1).cast()
    }
}

pub(crate) unsafe fn free_extensions(driver: *mut Driver) {
    unsafe {
        let mut at = Driver::extensions(driver).cast::<*mut Extension>().read();
        while let Some(extension) = NonNull::new(at) {
            at = extension.as_ref().next;
            memory::give_back(extension.cast());
        }
    }
}

type TimerRoutine = unsafe extern "win64" fn(*mut ExtendedTimer, *mut u8);

#[repr(C)]
pub(super) struct ExtendedTimer {
    timer: Timer,
    call: deferred::Call,
    routine: Option<TimerRoutine>,
    context: *mut u8,
}

unsafe extern "win64" fn on_timer(_: *mut deferred::Call, timer: *mut u8, _: u64, _: u64) {
    let timer = timer.cast::<ExtendedTimer>();
    unsafe {
        if let Some(routine) = (*timer).routine {
            routine(timer, (*timer).context);
        }
    }
}

pub(super) unsafe extern "win64" fn allocate_timer(
    routine: Option<TimerRoutine>,
    context: *mut u8,
    attributes: u32,
) -> *mut ExtendedTimer {
    const IS_NOTIFICATION: u32 = 1 << 31;
    let Some(made) = memory::take(size_of::<ExtendedTimer>(), TAG) else {
        return ptr::null_mut();
    };
    let timer = made.cast::<ExtendedTimer>().as_ptr();
    let kind = if attributes & IS_NOTIFICATION != 0 {
        kind::NOTIFICATION_TIMER
    } else {
        kind::SYNCHRONIZATION_TIMER
    };
    unsafe {
        Timer::begin(&raw mut (*timer).timer, kind);
        deferred::Call::begin(&raw mut (*timer).call, on_timer, timer.cast());
        (*timer).routine = routine;
        (*timer).context = context;
    }
    timer
}

pub(super) unsafe extern "win64" fn set_extended_timer(
    timer: *mut ExtendedTimer,
    at: i64,
    period: i64,
    _parameters: *const u8,
) -> u8 {
    const TICKS_PER_MILLISECOND: i64 = 10_000;
    let period = (period.max(0) / TICKS_PER_MILLISECOND) as u32;
    unsafe {
        let call = if (*timer).routine.is_some() {
            &raw mut (*timer).call
        } else {
            ptr::null_mut()
        };
        dispatcher::set_timer(&raw mut (*timer).timer, time::due(at), period, call)
    }
    .into()
}

pub(super) unsafe extern "win64" fn cancel_extended_timer(
    timer: *mut ExtendedTimer,
    _parameters: *const u8,
) -> u8 {
    unsafe {
        let was_set = dispatcher::cancel_timer(&raw mut (*timer).timer);
        was_set || deferred::remove(&raw mut (*timer).call)
    }
    .into()
}

pub(super) unsafe extern "win64" fn delete_extended_timer(
    timer: *mut ExtendedTimer,
    _cancels: u8,
    _waits: u8,
    _parameters: *const u8,
) -> u8 {
    unsafe {
        let was_set = cancel_extended_timer(timer, ptr::null());
        deferred::flush();
        memory::give_back(NonNull::new_unchecked(timer.cast()));
        was_set
    }
}

type CallbackRoutine = unsafe extern "win64" fn(*mut u8, *mut u8, *mut u8);

const MOST_CALLBACKS: usize = 64;
const MOST_NAME: usize = 64;

struct Callback {
    name: [u16; MOST_NAME],
    len: usize,
    first: *mut Registration,
}

#[repr(C)]
pub(super) struct Registration {
    next: *mut Registration,
    routine: CallbackRoutine,
    context: *mut u8,
    callback: *mut Callback,
}

struct Callbacks([*mut Callback; MOST_CALLBACKS]);

unsafe impl Send for Callbacks {}

static CALLBACKS: Spin<Callbacks> = Spin::new(Callbacks([ptr::null_mut(); MOST_CALLBACKS]));

#[repr(C)]
pub(super) struct Attributes {
    len: u64,
    root: u64,
    name: *const crate::driver::UnicodeString,
}

pub(super) unsafe extern "win64" fn create_callback(
    to: *mut *mut u8,
    attributes: *const Attributes,
    creates: u8,
    _allows_several: u8,
) -> u32 {
    let mut callbacks = CALLBACKS.lock();
    unsafe {
        let text = attributes
            .as_ref()
            .and_then(|attributes| attributes.name.as_ref());
        let name = text.map_or(&[][..], |text| {
            core::slice::from_raw_parts(text.letters, usize::from(text.len / 2))
        });
        if name.len() > MOST_NAME {
            return OBJECT_NAME_INVALID;
        }
        let known = callbacks.0.iter().copied().find(|&callback| {
            !callback.is_null()
                && !name.is_empty()
                && (&(*callback).name)[..(*callback).len] == *name
        });
        if let Some(known) = known {
            object::reference(NonNull::new_unchecked(known.cast()));
            to.write(known.cast());
            return SUCCESS;
        }
        if creates == 0 {
            return OBJECT_NAME_NOT_FOUND;
        }
        let Some(free) = callbacks.0.iter_mut().find(|callback| callback.is_null()) else {
            return INSUFFICIENT_RESOURCES;
        };
        let Some(made) = object::create(&object::CALLBACK, size_of::<Callback>()) else {
            return INSUFFICIENT_RESOURCES;
        };
        let callback = made.cast::<Callback>().as_ptr();
        (&mut (*callback).name)[..name.len()].copy_from_slice(name);
        (*callback).len = name.len();
        *free = callback;
        to.write(callback.cast());
    }
    SUCCESS
}

pub(crate) unsafe fn forget_callback(callback: NonNull<u8>) {
    let mut callbacks = CALLBACKS.lock();
    for known in &mut callbacks.0 {
        if ptr::eq(*known, callback.as_ptr().cast()) {
            *known = ptr::null_mut();
        }
    }
}

pub(super) unsafe extern "win64" fn register_callback(
    callback: *mut u8,
    routine: CallbackRoutine,
    context: *mut u8,
) -> *mut Registration {
    let callback = callback.cast::<Callback>();
    let Some(made) = memory::take(size_of::<Registration>(), TAG) else {
        return ptr::null_mut();
    };
    let made = made.cast::<Registration>().as_ptr();
    let _callbacks = CALLBACKS.lock();
    unsafe {
        object::reference(NonNull::new_unchecked(callback.cast()));
        made.write(Registration {
            next: (*callback).first,
            routine,
            context,
            callback,
        });
        (*callback).first = made;
    }
    made
}

pub(super) unsafe extern "win64" fn unregister_callback(registration: *mut Registration) {
    unsafe {
        let callback = (*registration).callback;
        {
            let _callbacks = CALLBACKS.lock();
            list::unlink(&raw mut (*callback).first, registration, |known| {
                &raw mut (*known).next
            });
        }
        memory::give_back(NonNull::new_unchecked(registration.cast()));
        object::dereference(NonNull::new_unchecked(callback.cast()));
    }
}

pub(super) unsafe extern "win64" fn notify_callback(
    callback: *mut u8,
    first: *mut u8,
    second: *mut u8,
) {
    let callback = callback.cast::<Callback>();
    let mut called = [None; MOST_CALLBACKS];
    {
        let _callbacks = CALLBACKS.lock();
        let mut at = unsafe { (*callback).first };
        for place in &mut called {
            let Some(registration) = (unsafe { at.as_ref() }) else {
                break;
            };
            *place = Some((registration.routine, registration.context));
            at = registration.next;
        }
    }
    for (routine, context) in called.into_iter().flatten() {
        unsafe { routine(context, first, second) };
    }
}

#[repr(C)]
pub(super) struct Interrupt {
    kind: i16,
    len: i16,
    line: ListEntry,
    service: [u64; 2],
    message: u32,
    context: u64,
    own_lock: u64,
    ticks: u32,
    lock: *const AtomicU64,
    dispatch: u64,
    vector: u32,
    level: u8,
    highest_level: Level,
}

pub(super) unsafe extern "win64" fn acquire_interrupt(interrupt: *mut Interrupt) -> Level {
    unsafe {
        let before = level::raise((*interrupt).highest_level);
        super::kernel::acquire_lock((*interrupt).lock);
        before
    }
}

pub(super) unsafe extern "win64" fn release_interrupt(interrupt: *mut Interrupt, to: Level) {
    unsafe { super::kernel::release_lock_and_lower((*interrupt).lock, to) };
}

pub(super) unsafe extern "win64" fn synchronize(
    interrupt: *mut Interrupt,
    routine: unsafe extern "win64" fn(*mut u8) -> u8,
    context: *mut u8,
) -> u8 {
    unsafe {
        let before = acquire_interrupt(interrupt);
        let done = routine(context);
        release_interrupt(interrupt, before);
        done
    }
}

pub(super) unsafe extern "win64" fn active_processors() -> u64 {
    processor::all_mask()
}

pub(super) extern "win64" fn cache_line() -> u32 {
    64
}

pub(super) unsafe extern "win64" fn stack_limits(low: *mut u64, high: *mut u64) {
    let (limit, base) = unsafe { Thread::stack(Thread::current()) };
    unsafe {
        low.write(limit);
        high.write(base);
    }
}

pub(super) unsafe extern "win64" fn flush_deferred_calls() {
    deferred::flush();
}

pub(super) unsafe extern "win64" fn set_coalescable_timer(
    timer: *mut Timer,
    at: i64,
    period: u32,
    _delay: u32,
    call: *mut deferred::Call,
) -> u8 {
    unsafe { dispatcher::set_timer(timer, time::due(at), period, call) }.into()
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn break_point() {
    naked_asm!("int3", "ret")
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn square_root() {
    naked_asm!("sqrtsd xmm0, xmm0", "ret")
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn short_square_root() {
    naked_asm!("sqrtss xmm0, xmm0", "ret")
}

pub(super) unsafe extern "win64" fn create_driver(name: *const UnicodeString, entry: u64) -> u32 {
    unsafe { driver::create(name, entry) }
}

pub(super) extern "win64" fn pure_call() -> ! {
    const PURE_CALL: u64 = 0x1e;
    stop(PURE_CALL, [0; 4])
}

pub(super) trait Written: Letter + From<u8> {
    type Converter: Default;

    fn write(converter: &mut Self::Converter, unit: Unit, put: impl FnMut(Self));
}

impl Written for u8 {
    type Converter = ();

    fn write((): &mut (), unit: Unit, put: impl FnMut(Self)) {
        match unit {
            Unit::Byte(byte) => [byte].into_iter().for_each(put),
            Unit::Wide(letter) => {
                let bytes = nls::ansi().narrower().next(letter);
                bytes.iter().copied().for_each(put);
            }
        }
    }
}

pub(super) struct Reading(Widener<'static>);

impl Default for Reading {
    fn default() -> Self {
        Self(nls::ansi().widener())
    }
}

impl Written for u16 {
    type Converter = Reading;

    fn write(Reading(widener): &mut Reading, unit: Unit, put: impl FnMut(Self)) {
        match unit {
            Unit::Byte(byte) => widener.next(byte).iter().copied().for_each(put),
            Unit::Wide(letter) => [letter].into_iter().for_each(put),
        }
    }
}

unsafe fn write_text<L: Written>(
    to: *mut L,
    room: usize,
    text: *const L,
    arguments: *const u64,
) -> i32 {
    let mut len = 0;
    let mut converter = L::Converter::default();
    let mut put = |unit: Unit| {
        L::write(&mut converter, unit, |letter| {
            if len < room {
                unsafe { to.add(len).write(letter) };
            }
            len += 1;
        });
    };
    unsafe { format(text, arguments, &mut put) };
    if len < room {
        unsafe { to.add(len).write(L::from(0)) };
    }
    if len > room { -1 } else { len as i32 }
}

pub(super) unsafe extern "win64" fn write_list<L: Written>(
    to: *mut L,
    room: usize,
    text: *const L,
    arguments: *const u64,
) -> i32 {
    unsafe { write_text(to, room, text, arguments) }
}

unsafe extern "win64" fn write_given<L: Written>(given: *const u64) -> i32 {
    unsafe {
        let [to, room, text] = given.cast::<[u64; 3]>().read();
        write_text(to as *mut L, room as usize, text as *const L, given.add(3))
    }
}

#[unsafe(naked)]
pub(super) unsafe extern "win64" fn write_letters<L: Written>() -> i32 {
    naked_asm!(
        "mov [rsp + 8], rcx",
        "mov [rsp + 16], rdx",
        "mov [rsp + 24], r8",
        "mov [rsp + 32], r9",
        "lea rcx, [rsp + 8]",
        "sub rsp, 40",
        "call {write}",
        "add rsp, 40",
        "ret",
        write = sym write_given::<L>,
    )
}

pub(super) unsafe extern "win64" fn create_uuid(to: *mut [u64; 2]) -> u32 {
    const VERSION: u64 = 0x4000 << 48;
    const VARIANT: u64 = 0x80;
    let mut words = [0; 2];
    for word in &mut words {
        let mut has_made = false;
        for _ in 0..16 {
            has_made = has_made || unsafe { core::arch::x86_64::_rdrand64_step(word) } == 1;
        }
        if !has_made {
            return UNSUCCESSFUL;
        }
    }
    words[0] = words[0] & !(0xf000 << 48) | VERSION;
    words[1] = words[1] & !0xc0 | VARIANT;
    unsafe { to.write(words) };
    SUCCESS
}

#[repr(C)]
struct Kept {
    given: [u64; 4],
}

fn keep(given: [u64; 4]) -> *mut u8 {
    let Some(made) = memory::take(size_of::<Kept>(), TAG) else {
        return ptr::null_mut();
    };
    unsafe { made.cast::<Kept>().write(Kept { given }) };
    made.as_ptr()
}

pub(super) unsafe extern "win64" fn keep_counters(to: *mut *mut u8, given: u64) -> u32 {
    let made = keep([given, 0, 0, 0]);
    if made.is_null() {
        return INSUFFICIENT_RESOURCES;
    }
    unsafe { to.write(made) };
    SUCCESS
}

type TextOf<L> = (*mut L, usize, *const L);

unsafe fn write_checked<L: Written>((to, room, text): TextOf<L>, arguments: *const u64) -> i32 {
    unsafe {
        let len = write_text(to, room, text, arguments);
        if len < 0 || len as usize >= room {
            if room != 0 {
                to.write(L::from(0));
            }
            return -1;
        }
        len
    }
}

pub(super) unsafe extern "win64" fn write_list_checked<L: Written>(
    to: *mut L,
    room: usize,
    text: *const L,
    arguments: *const u64,
) -> i32 {
    unsafe { write_checked((to, room, text), arguments) }
}

pub(super) unsafe extern "win64" fn write_some_checked<L: Written>(
    to: *mut L,
    room: usize,
    most: usize,
    text: *const L,
    arguments: *const u64,
) -> i32 {
    let room = room.min(most.saturating_add(1));
    unsafe {
        let len = write_text(to, room, text, arguments);
        if room != 0 && (len < 0 || len as usize >= room) {
            to.add(room - 1).write(L::from(0));
            return -1;
        }
        len
    }
}

pub(super) unsafe extern "win64" fn write_unbounded<L: Written>(
    to: *mut L,
    text: *const L,
    arguments: *const u64,
) -> i32 {
    unsafe { write_text(to, usize::MAX, text, arguments) }
}

unsafe extern "win64" fn write_given_checked<L: Written>(given: *const u64) -> i32 {
    unsafe {
        let [to, room, text] = given.cast::<[u64; 3]>().read();
        write_checked(
            (to as *mut L, room as usize, text as *const L),
            given.add(3),
        )
    }
}

unsafe extern "win64" fn write_given_unbounded<L: Written>(given: *const u64) -> i32 {
    unsafe {
        let [to, text] = given.cast::<[u64; 2]>().read();
        write_text(to as *mut L, usize::MAX, text as *const L, given.add(2))
    }
}

macro_rules! variadic_writers {
    ($($name:ident => $to:ident;)*) => {
        $(#[unsafe(naked)]
        pub(super) unsafe extern "win64" fn $name<L: Written>() -> i32 {
            naked_asm!(
                "mov [rsp + 8], rcx",
                "mov [rsp + 16], rdx",
                "mov [rsp + 24], r8",
                "mov [rsp + 32], r9",
                "lea rcx, [rsp + 8]",
                "sub rsp, 40",
                "call {write}",
                "add rsp, 40",
                "ret",
                write = sym $to::<L>,
            )
        })*
    };
}

variadic_writers! {
    write_letters_checked => write_given_checked;
    write_letters_unbounded => write_given_unbounded;
}
