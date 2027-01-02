use std::collections::{HashMap, VecDeque};
use std::io;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Duration;

use rikka_nt_abi::layout::{narrow_teb, teb};
use rikka_nt_abi::memory::{HIGHEST_USER_ADDRESS, PAGE_SIZE};
use rikka_nt_abi::{ClientId, Context, NtStatus, UnicodeString};
use rikka_nt_shared::{Condvar, Mutex};
use rustix::io::Errno;
use rustix::process::Pid;
use rustix::thread::futex;
use rustix::time::Timespec;

use crate::cpu::{self, BLOCK_LEN, INTERRUPT, ThreadBlock, User, Vectors, blocked, request};
use crate::debugging;
use crate::drivers;
use crate::memory::{AddressSpace, Placement, Protect, Stack};
use crate::narrow::{self, Narrow};
use crate::objects::{Deadline, Event, Object};
use crate::process::{NORMAL_PRIORITY, Process};
use crate::session::Session;
use crate::shared_data::system_time;
use crate::topology::Topology;

const TEB_LEN: usize = 2 * PAGE_SIZE;
const START_FRAME_LEN: usize = 0x28;
const FROZEN: u32 = 1 << 16;
const KERNEL_STACK_LEN: usize = 0x10_0000;
const NANOSECONDS: u64 = 1_000_000_000;
pub(crate) const STILL_ACTIVE: u32 = 0x103;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Start {
    pub(crate) routine: u64,
    pub(crate) argument: u64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct NewThread {
    pub(crate) start: Start,
    pub(crate) stack_reserve: usize,
    pub(crate) stack_commit: usize,
    pub(crate) is_suspended: bool,
}

#[derive(Debug)]
pub(crate) struct Thread {
    pub(crate) client: ClientId,
    pub(crate) teb: u64,
    pub(crate) created: i64,
    pub(crate) exited: Event,
    stack: Stack,
    narrow: Option<NarrowSide>,
    start: Start,
    exit_status: AtomicU32,
    is_alerted: AtomicU32,
    is_wait_alerted: AtomicBool,
    suspended: AtomicU32,
    debug: Mutex<[u64; 6]>,
    replacement: Mutex<Option<Box<Context>>>,
    is_announced: AtomicBool,
    hides_from_debugger: AtomicBool,
    requests: AtomicU32,
    is_holding: AtomicBool,
    alert: Event,
    apcs: Mutex<Apcs>,
    held: Mutex<Held>,
    is_held: Condvar,
    impersonated: Mutex<Option<Arc<Object>>>,
    settings: Mutex<Settings>,
}

#[derive(Clone, Copy, Debug)]
struct NarrowSide {
    process: Narrow,
    stack: Stack,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Settings {
    pub(crate) priority: i32,
    boost: Option<i32>,
    pub(crate) processors: Option<u64>,
    pub(crate) ideal_processor: u8,
    pub(crate) description: String,
}

fn nicest_allowed() -> Option<i32> {
    static ALLOWED: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    const NEUTRAL: i32 = 20;
    *ALLOWED.get_or_init(|| {
        let limit = rustix::process::getrlimit(rustix::process::Resource::Nice);
        let least = limit
            .current
            .map_or(-NEUTRAL, |limit| NEUTRAL - limit as i32);
        (least <= 0).then_some(least)
    })
}

fn niceness(priority: i32) -> i32 {
    match priority {
        ..=-15 => 19,
        -14..=-2 => 10,
        -1 => 5,
        0 => 0,
        1 => -5,
        2..=14 => -10,
        _ => -15,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Apc {
    pub(crate) routine: u64,
    pub(crate) arguments: [u64; 3],
    pub(crate) is_special: bool,
    pub(crate) takes_context: bool,
}

impl Apc {
    pub(crate) fn new(routine: u64, arguments: [u64; 3]) -> Self {
        Self {
            routine,
            arguments,
            is_special: false,
            takes_context: false,
        }
    }
}

#[derive(Debug, Default)]
struct Apcs {
    special: VecDeque<Apc>,
    ordinary: VecDeque<Apc>,
}

#[derive(Debug, Default)]
struct Held {
    context: Option<Box<Context>>,
    vectors: Option<Box<Vectors>>,
    is_changed: bool,
}

pub(crate) fn process_identifier() -> u64 {
    u64::from(rikka_nt_shared::process_id()) * 8
}

fn thread_identifier() -> u64 {
    let id = unsafe { libc::gettid() };
    id as u64 * 8 + 4
}

pub(crate) fn wait_on(word: &AtomicU32, value: u32, deadline: Deadline) -> NtStatus {
    let (at, flags) = match deadline {
        Deadline::Never => (None, futex::Flags::empty()),
        Deadline::Monotonic(at) => (Some(at), futex::Flags::empty()),
        Deadline::Realtime(at) => (Some(at), futex::Flags::CLOCK_REALTIME),
    };
    let at = at.map(|at| Timespec {
        tv_sec: (at / NANOSECONDS) as i64,
        tv_nsec: (at % NANOSECONDS) as i64,
    });
    let any = std::num::NonZeroU32::MAX;
    match blocked(|| futex::wait_bitset(word, flags, value, at.as_ref(), any)) {
        Err(Errno::TIMEDOUT) => NtStatus::TIMEOUT,
        Ok(()) | Err(Errno::AGAIN | Errno::INTR) => NtStatus::SUCCESS,
        Err(error) => {
            tracing::error!("failed to wait: {error}");
            NtStatus::UNSUCCESSFUL
        }
    }
}

impl Thread {
    fn new(
        memory: &AddressSpace,
        process_environment: u64,
        narrow: Option<Narrow>,
        new: NewThread,
    ) -> Result<Self, NtStatus> {
        let client = ClientId {
            process: process_identifier(),
            thread: thread_identifier(),
        };
        let asked = memory.allocate_stack(new.stack_reserve, new.stack_commit)?;
        let (stack, narrow, teb_len) = match narrow {
            Some(process) => {
                let wide =
                    memory.allocate_stack(narrow::WIDE_STACK_RESERVE, narrow::WIDE_STACK_COMMIT)?;
                let side = NarrowSide {
                    process,
                    stack: asked,
                };
                (wide, Some(side), TEB_LEN + narrow::TEB_LEN)
            }
            None => (asked, None, TEB_LEN),
        };
        let Range { start, .. } = memory.allocate(
            BLOCK_LEN + teb_len,
            Placement::ANYWHERE,
            Protect::READ_WRITE,
        )?;
        let base = (start + BLOCK_LEN) as u64;
        unsafe { (start as *mut ThreadBlock).write(ThreadBlock::new(start as u64)) };
        let field = |offset: usize| User::<u64>::new(base + offset as u64);
        field(teb::STACK_BASE).write(stack.base as u64)?;
        field(teb::STACK_LIMIT).write(stack.limit as u64)?;
        field(teb::DEALLOCATION_STACK).write(stack.allocation as u64)?;
        field(teb::SELF).write(base)?;
        field(teb::PEB).write(process_environment)?;
        field(teb::CLIENT_ID).cast().write(client)?;
        field(teb::REAL_CLIENT_ID).cast().write(client)?;
        field(teb::STATIC_UNICODE_STRING)
            .cast()
            .write(UnicodeString {
                maximum_length: teb::STATIC_UNICODE_BUFFER_LEN,
                buffer: base + teb::STATIC_UNICODE_BUFFER as u64,
                ..UnicodeString::default()
            })?;
        if let Some(side) = &narrow {
            narrow::describe_thread(side.process, base, &side.stack, client)?;
        }
        Ok(Self {
            client,
            teb: base,
            created: system_time(),
            exited: Event::new(true, false),
            stack,
            narrow,
            start: new.start,
            exit_status: AtomicU32::new(STILL_ACTIVE),
            is_alerted: AtomicU32::new(0),
            is_wait_alerted: AtomicBool::new(false),
            is_holding: AtomicBool::new(false),
            suspended: AtomicU32::new(new.is_suspended.into()),
            debug: Mutex::default(),
            replacement: Mutex::default(),
            is_announced: AtomicBool::new(false),
            hides_from_debugger: AtomicBool::new(false),
            requests: AtomicU32::new(0),
            alert: Event::new(false, false),
            apcs: Mutex::default(),
            held: Mutex::default(),
            is_held: Condvar::new(),
            impersonated: Mutex::default(),
            settings: Mutex::default(),
        })
    }

    pub(crate) fn mark_initial(&self) -> Result<(), NtStatus> {
        let wide = self.teb + teb::SAME_TEB_FLAGS as u64;
        User::new(wide).write(teb::INITIAL_THREAD)?;
        if self.narrow.is_some() {
            let narrow = narrow::thread_block(self.teb) + narrow_teb::SAME_TEB_FLAGS as u64;
            User::new(narrow).write(teb::INITIAL_THREAD)?;
        }
        Ok(())
    }

    pub(crate) fn id(&self) -> u32 {
        self.client.thread as u32
    }

    pub(crate) fn stack_range(&self) -> (u64, u64) {
        (self.stack.base as u64, self.stack.limit as u64)
    }

    pub(crate) fn start_address(&self) -> u64 {
        self.start.routine
    }

    pub(crate) fn exit_status(&self) -> u32 {
        self.exit_status.load(Ordering::Acquire)
    }

    pub(crate) fn set_exit_status(&self, status: NtStatus) {
        self.exit_status.store(status.0, Ordering::Release);
    }

    pub(crate) fn end(&self, status: NtStatus) {
        let _ = self.exit_status.compare_exchange(
            STILL_ACTIVE,
            status.0,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
        if let Err(status) = self.exited.set() {
            tracing::error!(%status, "failed to report thread exit");
        }
    }

    pub(crate) fn hide_from_debugger(&self) {
        self.hides_from_debugger.store(true, Ordering::Relaxed);
    }

    pub(crate) fn is_hidden_from_debugger(&self) -> bool {
        self.hides_from_debugger.load(Ordering::Relaxed)
    }

    pub(crate) fn announce(&self) -> bool {
        self.is_announced.swap(true, Ordering::AcqRel)
    }

    pub(crate) fn forget_announcement(&self) -> bool {
        self.is_announced.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn requests(&self) -> *const AtomicU32 {
        &raw const self.requests
    }

    fn interrupt(&self, wanted: u32) {
        self.requests.fetch_or(wanted, Ordering::SeqCst);
        let process = self.client.process as i32 / 8;
        let thread = self.client.thread as i32 / 8;
        unsafe { libc::syscall(libc::SYS_tgkill, process, thread, INTERRUPT) };
    }

    pub(crate) fn terminate(&self, status: NtStatus) {
        self.set_exit_status(status);
        self.interrupt(request::TERMINATE);
    }

    pub(crate) fn suspend(&self) -> u32 {
        self.keep(1) % FROZEN
    }

    pub(crate) fn freeze(&self) {
        self.keep(FROZEN);
    }

    pub(crate) fn thaw(&self) {
        let before = self.suspended.fetch_sub(FROZEN, Ordering::AcqRel);
        if before == FROZEN {
            self.wake();
        }
    }

    fn keep(&self, weight: u32) -> u32 {
        let before = self.suspended.fetch_add(weight, Ordering::AcqRel);
        if before == 0 {
            self.interrupt(request::SUSPEND);
        }
        before
    }

    fn wake(&self) {
        let _ = futex::wake(&self.suspended, futex::Flags::empty(), 1);
    }

    pub(crate) fn hold(&self, context: &mut Context, mut vectors: Option<&mut Vectors>) -> bool {
        let mut is_changed = false;
        loop {
            self.is_holding.store(true, Ordering::SeqCst);
            is_changed |= self.expose(context, vectors.as_deref_mut(), || self.stay());
            self.is_holding.store(false, Ordering::SeqCst);
            let asked = self.requests.load(Ordering::SeqCst);
            if asked & request::SUSPEND == 0 || asked & request::TERMINATE != 0 {
                return is_changed;
            }
        }
    }

    fn stay(&self) {
        loop {
            self.requests.fetch_and(!request::SUSPEND, Ordering::SeqCst);
            self.wait_until_resumed();
            let is_ending = self.requests.load(Ordering::SeqCst) & request::TERMINATE != 0;
            if self.suspended.load(Ordering::SeqCst) == 0 || is_ending {
                return;
            }
        }
    }

    pub(crate) fn is_holding(&self) -> bool {
        self.is_holding.load(Ordering::SeqCst)
    }

    pub(crate) fn expose(
        &self,
        context: &mut Context,
        vectors: Option<&mut Vectors>,
        stay: impl FnOnce(),
    ) -> bool {
        self.add_debug(context);
        let mut held = self.held.lock();
        held.context = Some(Box::new(*context));
        held.vectors = vectors.as_deref().copied().map(Box::new);
        held.is_changed = false;
        self.is_held.notify_all();
        drop(held);
        stay();
        let mut held = self.held.lock();
        let is_changed = std::mem::take(&mut held.is_changed);
        if let Some(changed) = held.context.take()
            && is_changed
        {
            *context = *changed;
        }
        if let (Some(vectors), Some(changed)) = (vectors, held.vectors.take()) {
            *vectors = *changed;
        }
        drop(held);
        if is_changed {
            self.set_debug(context.debug);
        }
        is_changed
    }

    pub(crate) fn debug(&self) -> [u64; 6] {
        *self.debug.lock()
    }

    pub(crate) fn add_debug(&self, context: &mut Context) {
        const STATUS: usize = 4;
        let stopped = context.debug[STATUS];
        context.debug = self.debug();
        if stopped != 0 {
            context.debug[STATUS] = stopped;
        }
    }

    pub(crate) fn set_debug(&self, wanted: [u64; 6]) {
        const CONTROLS: u64 = 0xffff_0355;
        let [first, second, third, fourth, _, control] = wanted;
        let [first, second, third, fourth] = [first, second, third, fourth].map(|address| {
            if address > HIGHEST_USER_ADDRESS as u64 {
                0
            } else {
                address
            }
        });
        let registers = [first, second, third, fourth, 0, control & CONTROLS];
        let before = std::mem::replace(&mut *self.debug.lock(), registers);
        if before != registers {
            cpu::watch(registers);
        }
    }

    pub(crate) fn replace_registers(&self, context: Context) {
        *self.replacement.lock() = Some(Box::new(context));
        self.requests.fetch_or(request::REPLACE, Ordering::SeqCst);
    }

    pub(crate) fn take_replacement(&self) -> Option<Box<Context>> {
        self.requests.fetch_and(!request::REPLACE, Ordering::SeqCst);
        self.replacement.lock().take()
    }

    pub(crate) fn with_context<T>(
        &self,
        does_change: bool,
        with: impl FnOnce(&mut Context, Option<&mut Vectors>) -> T,
    ) -> Result<T, NtStatus> {
        const LIMIT: Duration = Duration::from_secs(2);
        if self.id() == current_thread_id() {
            return Err(NtStatus::UNSUCCESSFUL);
        }
        let is_running = self.held.lock().context.is_none();
        if is_running && self.exit_status() != STILL_ACTIVE {
            return Err(NtStatus::UNSUCCESSFUL);
        }
        if is_running {
            self.suspend();
        }
        let is_missing = |held: &mut Held| held.context.is_none();
        let (mut held, _) = self
            .is_held
            .wait_timeout_while(self.held.lock(), LIMIT, is_missing);
        held.is_changed |= does_change;
        let Held {
            context, vectors, ..
        } = &mut *held;
        let done = context
            .as_mut()
            .map(|context| with(context, vectors.as_deref_mut()));
        drop(held);
        if is_running {
            self.resume();
        }
        done.ok_or(NtStatus::UNSUCCESSFUL)
    }

    pub(crate) fn queue_apc(&self, apc: Apc) -> Result<(), NtStatus> {
        if apc.is_special {
            self.apcs.lock().special.push_back(apc);
            self.interrupt(request::SPECIAL);
        } else {
            self.apcs.lock().ordinary.push_back(apc);
        }
        self.alert.set().map(drop)
    }

    pub(crate) fn next_apc(&self, tests_alert: bool) -> Option<Apc> {
        let mut apcs = self.apcs.lock();
        let special = apcs.special.pop_front();
        special.or_else(|| tests_alert.then(|| apcs.ordinary.pop_front())?)
    }

    pub(crate) fn has_apcs(&self) -> bool {
        let apcs = self.apcs.lock();
        !apcs.special.is_empty() || !apcs.ordinary.is_empty()
    }

    pub(crate) fn alert_wait(&self) -> Result<(), NtStatus> {
        self.is_wait_alerted.store(true, Ordering::Release);
        self.alert.set().map(drop)
    }

    pub(crate) fn take_alert(&self) -> bool {
        self.is_wait_alerted.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn alert_event(&self) -> &Event {
        &self.alert
    }

    pub(crate) fn alert(&self) {
        self.is_alerted.store(1, Ordering::Release);
        let _ = futex::wake(&self.is_alerted, futex::Flags::empty(), 1);
    }

    pub(crate) fn wait_for_alert(&self, deadline: Deadline) -> NtStatus {
        loop {
            if self.is_alerted.swap(0, Ordering::Acquire) != 0 {
                return NtStatus::ALERTED;
            }
            let waited = wait_on(&self.is_alerted, 0, deadline);
            if waited != NtStatus::SUCCESS {
                return waited;
            }
        }
    }

    fn host_id(&self) -> i32 {
        (self.client.thread / 8) as i32
    }

    pub(crate) fn settings(&self) -> Settings {
        self.settings.lock().clone()
    }

    pub(crate) fn set_priority(&self, priority: i32) {
        self.settings.lock().priority = priority;
        self.apply_priority();
    }

    pub(crate) fn boost(&self, priority: Option<i32>) {
        self.settings.lock().boost = priority;
        self.apply_priority();
    }

    pub(crate) fn process_priority(&self) -> i32 {
        let process = Session::current().process(self.client.process as u32);
        process.map_or(NORMAL_PRIORITY, |process| process.settings.base_priority())
    }

    pub(crate) fn apply_priority(&self) {
        let priority = {
            let settings = self.settings.lock();
            settings.boost.unwrap_or(settings.priority)
        };
        let priority = priority + self.process_priority() - NORMAL_PRIORITY;
        if let Some(least) = nicest_allowed() {
            let niceness = niceness(priority).max(least);
            unsafe { libc::setpriority(libc::PRIO_PROCESS, self.host_id() as u32, niceness) };
        }
    }

    pub(crate) fn set_processors(&self, processors: u64) -> Result<u64, NtStatus> {
        let topology = Topology::current();
        let all = topology.processors();
        let processors = processors & all;
        if processors == 0 {
            return Err(NtStatus::INVALID_PARAMETER);
        }
        topology
            .place(Pid::from_raw(self.host_id()), processors)
            .map_err(|_| NtStatus::INVALID_PARAMETER)?;
        let before = self.settings.lock().processors.replace(processors);
        Ok(before.unwrap_or(all))
    }

    pub(crate) fn set_ideal_processor(&self, processor: u8) -> u8 {
        std::mem::replace(&mut self.settings.lock().ideal_processor, processor)
    }

    pub(crate) fn describe(&self, description: String) {
        const LEN_LIMIT: usize = 15;
        let short = description.chars().take(LEN_LIMIT).collect::<String>();
        let process = self.client.process / 8;
        let path = format!("/proc/{process}/task/{}/comm", self.host_id());
        let _ = std::fs::write(path, short);
        self.settings.lock().description = description;
    }

    pub(crate) fn suspend_count(&self) -> u32 {
        self.suspended.load(Ordering::Acquire) % FROZEN
    }

    pub(crate) fn impersonated(&self) -> Option<Arc<Object>> {
        self.impersonated.lock().clone()
    }

    pub(crate) fn impersonate(&self, token: Option<Arc<Object>>) {
        let does_so = u32::from(token.is_some()).to_le_bytes();
        *self.impersonated.lock() = token;
        let Some(process) = Session::current().process(self.client.process as u32) else {
            return;
        };
        let wide = self.teb + teb::IS_IMPERSONATING as u64;
        let narrow = self.narrow.as_ref().map(|_| {
            let block = narrow::thread_block(self.teb);
            block + narrow_teb::IS_IMPERSONATING as u64
        });
        for at in [Some(wide), narrow].into_iter().flatten() {
            if let Err(status) = process.write_memory(at, &does_so) {
                tracing::debug!(%status, "failed to tell thread whom it acts for");
            }
        }
    }

    pub(crate) fn resume(&self) -> u32 {
        let before = self
            .suspended
            .try_update(Ordering::AcqRel, Ordering::Acquire, |count| {
                (count % FROZEN != 0).then(|| count - 1)
            })
            .unwrap_or_default();
        if before == 1 {
            self.wake();
        }
        before % FROZEN
    }

    pub(crate) fn wait_until_resumed(&self) {
        loop {
            let count = self.suspended.load(Ordering::Acquire);
            let is_ending = self.requests.load(Ordering::Acquire) & request::TERMINATE != 0;
            if count == 0 || is_ending {
                return;
            }
            let _ = futex::wait(&self.suspended, futex::Flags::empty(), count, None);
        }
    }

    fn run(&self) -> io::Result<()> {
        let alternate_stack = cpu::AlternateStack::install(self.teb as usize - BLOCK_LEN)?;
        cpu::attach(
            self.teb,
            self.narrow.map(|_| narrow::thread_block(self.teb)),
        )?;
        let block = (self.teb as usize - BLOCK_LEN) as *mut ThreadBlock;
        unsafe { (*block).join(self) };
        let direct_calls = cpu::catch_direct_calls()?;
        let entered = self.enter();
        unsafe { (*block).part() };
        entered.map_err(io::Error::other)?;
        drop(direct_calls);
        drop(alternate_stack);
        Ok(())
    }

    fn enter(&self) -> Result<(), NtStatus> {
        let dispatchers = &Session::current().dispatchers;
        let mut base = self.stack.base as u64;
        if let Some(side) = &self.narrow {
            base -= narrow::REGISTERS_LEN as u64;
            let start = [self.start.routine, self.start.argument];
            narrow::write_first_registers(side.process, self.teb, base, &side.stack, start)?;
        }
        let frame_len = START_FRAME_LEN as u64;
        let mut first = Context::starting_at(dispatchers.thread_start, base - frame_len);
        first.rcx = self.start.routine;
        first.rdx = self.start.argument;
        if self.suspended.load(Ordering::Acquire) != 0 {
            self.hold(&mut first, None);
        }
        debugging::tell_start(&mut first);
        let context_at = (first.rsp - size_of::<Context>() as u64) & !0xf;
        User::new(context_at).write(first)?;

        let mut initial = Context::starting_at(dispatchers.loader_start, context_at - frame_len);
        initial.rcx = context_at;
        initial.rdx = dispatchers.ntdll;
        cpu::enter_instrumented(&mut initial, dispatchers.loader_start);
        unsafe { cpu::run_guest(&initial) };
        Ok(())
    }

    fn release_blocks(&self, memory: &AddressSpace) {
        release(memory, self.teb as usize - BLOCK_LEN);
    }

    fn release_stacks(&self, memory: &AddressSpace) {
        let narrow = self.narrow.map(|side| side.stack.allocation);
        for base in std::iter::once(self.stack.allocation).chain(narrow) {
            release(memory, base);
        }
    }
}

fn release(memory: &AddressSpace, base: usize) {
    if let Err(status) = memory.release(base, 0) {
        tracing::warn!(%status, "failed to release thread memory");
    }
}

#[derive(Debug, Default)]
pub(crate) struct Threads {
    by_id: Mutex<HashMap<u32, Arc<Thread>>>,
    left: Condvar,
    are_ending: AtomicBool,
}

impl Threads {
    pub(crate) fn get(&self, id: u32) -> Option<Arc<Thread>> {
        self.by_id.lock().get(&id).cloned()
    }

    pub(crate) fn current(&self) -> Result<Arc<Thread>, NtStatus> {
        self.get(current_thread_id()).ok_or(NtStatus::INVALID_CID)
    }

    pub(crate) fn all(&self) -> Vec<Arc<Thread>> {
        self.by_id.lock().values().cloned().collect()
    }

    pub(crate) fn reap(&self) {
        let threads = std::mem::take(&mut *self.by_id.lock());
        for thread in threads.into_values() {
            unsafe { Arc::decrement_strong_count(Arc::as_ptr(&thread)) };
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.by_id.lock().len()
    }

    pub(crate) fn enlist(&self, new: NewThread) -> Result<Arc<Thread>, NtStatus> {
        let process = Process::current();
        let thread = Arc::new(Thread::new(
            &process.memory,
            process.peb,
            process.narrow,
            new,
        )?);
        self.by_id.lock().insert(thread.id(), thread.clone());
        Ok(thread)
    }

    fn run(&self, thread: &Thread) {
        if let Err(error) = thread.run() {
            tracing::error!("failed to run thread: {error}");
            thread.set_exit_status(NtStatus::UNSUCCESSFUL);
        }
        if let Some(subsystem) = &Session::current().subsystem {
            subsystem.thread_exited(thread.id());
        }
        let handles = &Process::current().handles;
        handles.cancel_io(|request| request.ends_with_thread(thread.id()));
        handles.abandon_mutants(thread.id());
        debugging::tell_thread_end(thread);
        drivers::thread_ends(Process::current().id(), thread.id(), thread.exit_status());
        self.by_id.lock().remove(&thread.id());
        self.left.notify_all();
        thread.end(NtStatus::SUCCESS);
        if let Err(error) = cpu::detach() {
            tracing::error!("failed to detach thread: {error}");
        }
        let memory = &Process::current().memory;
        thread.release_blocks(memory);
        if !self.are_ending.load(Ordering::Acquire) {
            thread.release_stacks(memory);
        }
    }

    pub(crate) fn end_others(&self, status: NtStatus) {
        const LIMIT: Duration = Duration::from_secs(1);
        self.are_ending.store(true, Ordering::Release);
        let own = current_thread_id();
        for thread in self.all() {
            if thread.id() != own {
                thread.terminate(status);
            }
        }
        let has_others = |threads: &mut HashMap<u32, Arc<Thread>>| threads.len() > 1;
        drop(
            self.left
                .wait_timeout_while(self.by_id.lock(), LIMIT, has_others),
        );
    }

    pub(crate) fn run_first(&self, thread: &Thread) -> NtStatus {
        self.run(thread);
        let mut threads = self.by_id.lock();
        while !threads.is_empty() {
            threads = self.left.wait(threads);
        }
        NtStatus(thread.exit_status())
    }

    pub(crate) fn spawn(&'static self, new: NewThread) -> Result<Arc<Thread>, NtStatus> {
        let (made, thread) = std::sync::mpsc::sync_channel(1);
        rikka_nt_shared::spawn(
            std::thread::Builder::new()
                .name("rikka-nt-thread".into())
                .stack_size(KERNEL_STACK_LEN),
            move || {
                let enlisted = self.enlist(new);
                let _ = made.send(enlisted.clone());
                if let Ok(thread) = enlisted {
                    self.run(&thread);
                }
            },
        )
        .map_err(|_| NtStatus::NO_MEMORY)?;
        thread.recv().map_err(|_| NtStatus::NO_MEMORY)?
    }
}

pub(crate) fn is_known_to_subsystem() -> bool {
    let state: u64;
    unsafe {
        std::arch::asm!(
            "mov {}, gs:[{}]",
            out(reg) state,
            const teb::WIN32_THREAD,
            options(nostack, readonly, preserves_flags),
        );
    }
    state != 0
}

/// The identifier user mode knows the calling thread by.
///
/// Threads of the kernel's own have none, for which this is zero.
pub fn current_thread_id() -> u32 {
    if !cpu::has_block() {
        return 0;
    }
    let id: u32;
    unsafe {
        std::arch::asm!(
            "mov {:e}, gs:[{}]",
            out(reg) id,
            const teb::REAL_CLIENT_ID + 8,
            options(nostack, readonly, preserves_flags),
        );
    }
    id
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct UserStack {
    pub(crate) allocation: usize,
    block: usize,
    is_narrow: bool,
}

impl UserStack {
    pub(crate) fn holding(address: usize) -> Option<Self> {
        let block: usize;
        unsafe {
            std::arch::asm!(
                "rdgsbase {}",
                out(reg) block,
                options(nostack, nomem, preserves_flags),
            );
        }
        if block == 0 {
            return None;
        }
        let wide = |offset: usize| unsafe { ((block + offset) as *const usize).read() };
        let allocation = wide(teb::DEALLOCATION_STACK);
        if (allocation..wide(teb::STACK_BASE)).contains(&address) {
            return Some(Self {
                allocation,
                block,
                is_narrow: false,
            });
        }
        let offset = unsafe { ((block + teb::NARROW_OFFSET) as *const u32).read() };
        let block = (offset != 0).then(|| block + offset as usize)?;
        let narrow = |offset: usize| unsafe { ((block + offset) as *const u32).read() } as usize;
        let allocation = narrow(narrow_teb::DEALLOCATION_STACK);
        (allocation..narrow(narrow_teb::STACK_BASE))
            .contains(&address)
            .then_some(Self {
                allocation,
                block,
                is_narrow: true,
            })
    }

    pub(crate) fn set_limit(self, limit: usize) {
        unsafe {
            if self.is_narrow {
                ((self.block + narrow_teb::STACK_LIMIT) as *mut u32).write(limit as u32);
            } else {
                ((self.block + teb::STACK_LIMIT) as *mut usize).write(limit);
            }
        }
    }
}
