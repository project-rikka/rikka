use core::arch::naked_asm;
use core::cell::UnsafeCell;
use core::mem::{MaybeUninit, offset_of, size_of};
use core::ptr::{self, NonNull};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use rikka_nt_executive::Tag;
use rikka_nt_executive::dump::{ThreadShape, ThreadStackShape};
use rikka_nt_ring0_abi::{PAGE_LEN, ThreadFacts};

use crate::dispatcher::{self, Header, Semaphore, Timer, WaitBlock, kind};
use crate::exception::Crossing;
use crate::level::{self, Level, PASSIVE};
use crate::list::ListEntry;
use crate::process::{self, Process};
use crate::space::{self, Rights};
use crate::trace::{self, Return};
use crate::{memory, object, processor, time};

const STACK_PAGES: usize = 6;
const TAG: Tag = Tag(u32::from_le_bytes(*b"Thre"));
const BURIAL_PRIORITY: i8 = 12;
const CLIENT_PRIORITY: i8 = 10;
const STILL_ACTIVE: u32 = 0x103;
const ENTRY_ROOM: u64 = 0x28;
const FLOATING_CONTROL: u32 = 0x1f80;
pub(crate) const OWN_BLOCKS: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub(crate) enum State {
    Ready = 1,
    Running = 2,
    Terminated = 4,
    Waiting = 5,
}

#[derive(Debug)]
#[repr(C)]
pub(crate) struct ApcState {
    pub(crate) lists: [ListEntry; 2],
    pub(crate) process: *mut Process,
    pub(crate) in_progress: u8,
    pub(crate) kernel_pending: u8,
    pub(crate) user_pending: u8,
    pub(crate) priority: i8,
    reserved: u32,
}

pub(crate) type Routine = unsafe extern "win64" fn(*mut u8);

#[derive(Debug)]
#[repr(C)]
pub(crate) struct Thread {
    pub(crate) header: Header,
    reserved_0: [u64; 2],
    initial_stack: u64,
    stack_limit: u64,
    stack_base: u64,
    reserved_1: [u64; 3],
    pub(crate) saved_stack: u64,
    reserved_2: [u64; 7],
    pub(crate) apc_state: ApcState,
    pub(crate) wait_status: i64,
    pub(crate) wait_blocks: *mut WaitBlock,
    pub(crate) line: ListEntry,
    queue: *mut Header,
    pub(crate) teb: u64,
    reserved_3: u64,
    pub(crate) timer: Timer,
    pub(crate) own_blocks: [WaitBlock; OWN_BLOCKS],
    reserved_4: [u64; 4],
    pub(crate) process: *mut Process,
    reserved_5: [u8; 0x232 - 0x228],
    pub(crate) previous_mode: u8,
    base_priority: i8,
    reserved_6: [u8; 0x24a - 0x234],
    pub(crate) apc_state_index: u8,
    reserved_7: [u8; 0x258 - 0x24b],
    pub(crate) saved_apc_state: ApcState,
    reserved_8: [u8; 0x2f8 - 0x288],
    pub(crate) entry_of_kernel: ListEntry,
    pub(crate) mutants: ListEntry,
    reserved_9: [u8; 0x4c0 - 0x318],
    pub(crate) created: u64,
    ended: u64,
    reserved_10: [u8; 0x4e0 - 0x4d0],
    pub(crate) start: u64,
    reserved_11: [u8; 0x508 - 0x4e8],
    pub(crate) client: Client,
    reserved_12: [u8; 0x550 - 0x518],
    pub(crate) top_level_irp: u64,
    reserved_13: u64,
    pub(crate) user_start: u64,
    reserved_14: [u8; 0x578 - 0x568],
    pub(crate) entry: ListEntry,
    reserved_15: [u8; 0x5a0 - 0x588],
    pub(crate) flags: u32,
    reserved_16: [u8; 0x5d8 - 0x5a4],
    exit_status: u32,
    reserved_17: [u8; 0x630 - 0x5dc],
    pub(crate) activity: *const u8,
    reserved_18: [u8; OWN_AT - 0x638],
    pub(crate) known: ListEntry,
    pub(crate) state: State,
    pub(crate) wait_count: u8,
    pub(crate) processor: u32,
    pub(crate) wait_level: Level,
    pub(crate) quantum_end: u64,
    pub(crate) affinity: u64,
    routine: Routine,
    context: *mut u8,
    pub(crate) orders: AtomicU64,
    pub(crate) orders_count: Semaphore,
    pub(crate) is_settled: AtomicBool,
    pub(crate) returns: [Return; trace::DEPTH],
    pub(crate) return_count: usize,
    assumed_token: *mut u8,
    pub(crate) crossings: *mut Crossing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub(crate) struct Client {
    pub(crate) process: u64,
    pub(crate) thread: u64,
}

pub(crate) const ANYWHERE: u64 = u64::MAX;
const APC_DISABLE_AT: usize = 0x1e4;
const SPECIAL_APC_DISABLE_AT: usize = 0x1e6;
const FIRST_ID: u64 = 12;
const ID_STEP: u64 = 8;
const OWN_AT: usize = 0xa00;
const IS_TERMINATED: u32 = 1;
const IS_OF_SYSTEM: u32 = 1 << 4;
const USER_MODE: u8 = 1;

const _: () = {
    assert!(offset_of!(Thread, saved_stack) == 0x58);
    assert!(offset_of!(Thread, apc_state.priority) == 0xc3);
    assert!(offset_of!(Thread, wait_status) == 0xc8);
    assert!(offset_of!(Thread, teb) == 0xf0);
    assert!(offset_of!(Thread, timer) == 0x100);
    assert!(offset_of!(Thread, own_blocks) == 0x140);
    assert!(offset_of!(Thread, process) == 0x220);
    assert!(offset_of!(Thread, previous_mode) == 0x232);
    assert!(offset_of!(Thread, apc_state_index) == 0x24a);
    assert!(offset_of!(Thread, saved_apc_state) == 0x258);
    assert!(offset_of!(Thread, entry_of_kernel) == 0x2f8);
    assert!(offset_of!(Thread, mutants) == 0x308);
    assert!(offset_of!(Thread, created) == 0x4c0);
    assert!(offset_of!(Thread, start) == 0x4e0);
    assert!(offset_of!(Thread, client) == 0x508);
    assert!(offset_of!(Thread, top_level_irp) == 0x550);
    assert!(offset_of!(Thread, user_start) == 0x560);
    assert!(offset_of!(Thread, entry) == 0x578);
    assert!(offset_of!(Thread, flags) == 0x5a0);
    assert!(offset_of!(Thread, exit_status) == 0x5d8);
    assert!(offset_of!(Thread, activity) == 0x630);
    assert!(offset_of!(Thread, known) == OWN_AT);
};

static NEXT_ID: AtomicU64 = AtomicU64::new(FIRST_ID);

impl Thread {
    pub(crate) fn shape() -> (ThreadShape, ThreadStackShape) {
        let shape = ThreadShape {
            processor_at: offset_of!(Self, processor) as u16,
            teb_at: offset_of!(Self, teb) as u16,
            kernel_stack_at: offset_of!(Self, saved_stack) as u16,
            initial_stack_at: offset_of!(Self, initial_stack) as u16,
            apc_process_at: (offset_of!(Self, apc_state) + offset_of!(ApcState, process)) as u16,
            state_at: offset_of!(Self, state) as u16,
            ..ThreadShape::default()
        };
        let stack = ThreadStackShape {
            limit_at: offset_of!(Self, stack_limit) as u32,
            base_at: offset_of!(Self, stack_base) as u32,
            ..ThreadStackShape::default()
        };
        (shape, stack)
    }

    pub(crate) unsafe fn stack(this: *mut Self) -> (u64, u64) {
        unsafe { ((*this).stack_limit, (*this).stack_base) }
    }

    pub(crate) unsafe fn replace_stack(this: *mut Self, stack: (u64, u64)) -> (u64, u64) {
        unsafe {
            let before = Self::stack(this);
            ((*this).stack_limit, (*this).stack_base) = stack;
            before
        }
    }

    pub(crate) unsafe fn apc_disable(this: *mut Self) -> *mut i16 {
        unsafe { this.byte_add(APC_DISABLE_AT).cast() }
    }

    pub(crate) unsafe fn special_apc_disable(this: *mut Self) -> *mut i16 {
        unsafe { this.byte_add(SPECIAL_APC_DISABLE_AT).cast() }
    }

    pub(crate) unsafe fn win32_thread(&self) -> u64 {
        const WIN32_THREAD_AT: usize = 0x1c8;
        unsafe {
            ptr::from_ref(self)
                .byte_add(WIN32_THREAD_AT)
                .cast::<u64>()
                .read()
        }
    }

    pub(crate) unsafe fn exit_status(this: *const Self) -> u32 {
        unsafe { (*this).exit_status }
    }

    pub(crate) unsafe fn is_terminated(this: *const Self) -> bool {
        unsafe { (*this).flags & IS_TERMINATED != 0 }
    }

    pub(crate) unsafe fn is_of_system(this: *const Self) -> bool {
        unsafe { (*this).flags & IS_OF_SYSTEM != 0 }
    }

    pub(crate) unsafe fn assumed_token(this: *const Self) -> *mut u8 {
        unsafe { (*this).assumed_token }
    }

    pub(crate) unsafe fn assume(this: *mut Self, token: *mut u8) -> *mut u8 {
        unsafe { ptr::replace(&raw mut (*this).assumed_token, token) }
    }

    pub(crate) fn priority(&self) -> i8 {
        self.apc_state.priority
    }

    pub(crate) fn current() -> *mut Self {
        processor::current_thread()
    }
}

unsafe fn prepare(thread: *mut Thread, priority: i8) {
    unsafe {
        Header::begin(&raw mut (*thread).header, kind::THREAD, 0);
        (*thread).apc_state.priority = priority;
        (*thread).base_priority = priority;
        for list in &mut (*thread).apc_state.lists {
            ListEntry::begin(list);
        }
        for entry in [
            &raw mut (*thread).line,
            &raw mut (*thread).mutants,
            &raw mut (*thread).entry,
            &raw mut (*thread).entry_of_kernel,
            &raw mut (*thread).known,
        ] {
            ListEntry::begin(entry);
        }
        Timer::begin(&raw mut (*thread).timer, kind::NOTIFICATION_TIMER);
        Semaphore::begin(&raw mut (*thread).orders_count, 0, i32::MAX);
        (*thread).affinity = ANYWHERE;
        (*thread).created = time::system_time();
        (*thread).exit_status = STILL_ACTIVE;
    }
}

unsafe fn belong_to(thread: *mut Thread, process: *mut Process, id: u64) {
    unsafe {
        (*thread).process = process;
        (*thread).apc_state.process = process;
        (*thread).client = Client {
            process: Process::id(process),
            thread: id,
        };
        process::enlist(process, thread);
    }
}

pub(crate) fn begin_idle() -> *mut Thread {
    let thread = memory::take(size_of::<Thread>(), TAG).expect("memory for a thread");
    let thread = thread.as_ptr().cast::<Thread>();
    unsafe {
        ptr::write_bytes(thread, 0, 1);
        prepare(thread, 0);
        (*thread).flags = IS_OF_SYSTEM;
        (*thread).state = State::Running;
    }
    thread
}

#[repr(C)]
struct Saved {
    floating_control: u64,
    registers: [u64; 6],
    next: u64,
}

unsafe fn give_stack(thread: *mut Thread, routine: Routine, context: *mut u8) -> bool {
    let Some(stack) = space::take(STACK_PAGES, Rights::DATA) else {
        return false;
    };
    let limit = stack.as_ptr() as u64;
    let base = limit + STACK_PAGES as u64 * PAGE_LEN;
    let saved = base - ENTRY_ROOM - size_of::<Saved>() as u64;
    unsafe {
        (*thread).initial_stack = base;
        (*thread).stack_base = base;
        (*thread).stack_limit = limit;
        (*thread).saved_stack = saved;
        (*thread).routine = routine;
        (*thread).context = context;
        (saved as *mut Saved).write(Saved {
            floating_control: FLOATING_CONTROL.into(),
            registers: [0; 6],
            next: entered as *const () as u64,
        });
    }
    true
}

pub(crate) fn create(routine: Routine, context: *mut u8, priority: i8) -> Option<NonNull<Thread>> {
    unsafe { create_in(process::system(), routine, context, priority) }
}

pub(crate) unsafe fn create_in(
    process: *mut Process,
    routine: Routine,
    context: *mut u8,
    priority: i8,
) -> Option<NonNull<Thread>> {
    let thread = object::create(&object::THREAD, size_of::<Thread>())?.cast::<Thread>();
    let made = thread.as_ptr();
    unsafe {
        prepare(made, priority);
        if !give_stack(made, routine, context) {
            object::dereference(thread.cast());
            return None;
        }
        (*made).flags = IS_OF_SYSTEM;
        (*made).start = routine as *const () as u64;
        belong_to(made, process, NEXT_ID.fetch_add(ID_STEP, Ordering::Relaxed));
        object::reference(thread.cast());
        dispatcher::start(made);
    }
    Some(thread)
}

pub(crate) unsafe fn stand_in(
    process: *mut Process,
    id: u64,
    facts: &ThreadFacts,
) -> Option<NonNull<Thread>> {
    let thread = object::create(&object::THREAD, size_of::<Thread>())?.cast::<Thread>();
    let made = thread.as_ptr();
    unsafe {
        prepare(made, CLIENT_PRIORITY);
        (*made).state = State::Waiting;
        (*made).teb = facts.teb;
        (*made).created = facts.created;
        (*made).start = facts.start;
        (*made).user_start = facts.start;
        (*made).previous_mode = USER_MODE;
        belong_to(made, process, id);
    }
    Some(thread)
}

pub(crate) unsafe fn settle(thread: NonNull<Thread>, routine: Routine) -> bool {
    let made = thread.as_ptr();
    unsafe {
        if (*made).is_settled.swap(true, Ordering::AcqRel) {
            return true;
        }
        if !give_stack(made, routine, made.cast()) {
            (*made).is_settled.store(false, Ordering::Release);
            return false;
        }
        object::reference(thread.cast());
        dispatcher::start(made);
    }
    true
}

pub(crate) unsafe fn note_ended(thread: *mut Thread, status: u32) {
    unsafe {
        (*thread).exit_status = status;
        (*thread).ended = time::system_time();
        (*thread).flags |= IS_TERMINATED;
    }
}

unsafe extern "C" fn entered() -> ! {
    unsafe {
        dispatcher::finish_switch();
        level::lower(PASSIVE);
        let thread = Thread::current();
        ((*thread).routine)((*thread).context);
        exit(0)
    }
}

pub(crate) fn exit(status: u32) -> ! {
    unsafe {
        let thread = Thread::current();
        note_ended(thread, status);
        process::discharge(thread);
    }
    dispatcher::leave()
}

#[unsafe(naked)]
pub(crate) unsafe extern "C" fn switch(from: *mut u64, to: u64) {
    naked_asm!(
        "push rbx",
        "push rbp",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "sub rsp, 8",
        "stmxcsr [rsp]",
        "mov [rdi], rsp",
        "mov rsp, rsi",
        "ldmxcsr [rsp]",
        "add rsp, 8",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rbp",
        "pop rbx",
        "ret",
    )
}

struct Burial(UnsafeCell<MaybeUninit<Semaphore>>);

unsafe impl Sync for Burial {}

static BURIAL: Burial = Burial(UnsafeCell::new(MaybeUninit::uninit()));

pub(crate) fn dead_count() -> *mut Semaphore {
    BURIAL.0.get().cast()
}

pub(crate) fn begin_burial() {
    unsafe { Semaphore::begin(dead_count(), 0, i32::MAX) };
    let made = create(bury, ptr::null_mut(), BURIAL_PRIORITY).expect("memory for a thread");
    unsafe { object::dereference(made.cast()) };
}

unsafe extern "win64" fn bury(_: *mut u8) {
    loop {
        unsafe {
            dispatcher::wait(&[dead_count().cast()], false, ptr::null_mut(), None);
            let Some(thread) = dispatcher::take_dead() else {
                continue;
            };
            let stack = (*thread.as_ptr()).stack_limit as *mut u8;
            space::give_back(NonNull::new_unchecked(stack));
            object::dereference(thread.cast());
        }
    }
}
