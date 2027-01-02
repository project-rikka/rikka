use std::sync::Arc;

use rikka_nt_abi::layout::{narrow_teb, teb};
use rikka_nt_abi::{ClientId, Context, Handle, NtStatus, ObjectAttributes, context_flags};
use rustix::thread::{ClockId, clock_nanosleep_absolute};
use rustix::time::Timespec;

use super::arguments::{DONE, Flag, Reply};
use super::fields::Fields;
use super::object::{expect_rights, process_for};
use super::process::NtStatusArgument;
use super::room;
use super::sync::{deadline, wait_for};
use super::system::processes::Counters;
use crate::access::right;
use crate::cpu::{User, Vectors, blocked, leave_guest};
use crate::debugging;
use crate::drivers::{self, Subject};
use crate::narrow;
use crate::objects::{Deadline, Held, Holding, Name, Object, read_text};
use crate::process::Process;
use crate::security::{Token, TokenKind};
use crate::session::Session;
use crate::shared_data::system_time;
use crate::shielding::allowed;
use crate::thread::{Apc, NewThread, STILL_ACTIVE, Start, Thread, current_thread_id};
use crate::topology::Topology;

const CREATE_SUSPENDED: u32 = 0x1;
const HIDE_FROM_DEBUGGER: u32 = 0x4;
const ATTRIBUTE_NUMBER: u64 = 0xffff;
const ATTRIBUTE_CLIENT_ID: u64 = 3;
const ATTRIBUTE_TEB: u64 = 4;
const DEFAULT_STACK_RESERVE: u64 = 0x10_0000;
const DEFAULT_STACK_COMMIT: u64 = 0x1000;

const BASIC: u32 = 0;
const AFFINITY: u32 = 4;
const QUERY_START_ADDRESS: u32 = 9;
const IS_LAST: u32 = 12;
const HIDDEN: u32 = 17;
const IS_TERMINATED: u32 = 20;
const STORAGE_ADDRESS: u32 = 15;
const NARROW_REGISTERS: u32 = 29;
const TEB_CONTENTS: u32 = 26;
const TEB_CONTENTS_AT_ONCE: u32 = 58;

pub(super) fn thread_of(handle: Handle) -> Result<Arc<Thread>, NtStatus> {
    let process = Process::current();
    if handle == Handle::CURRENT_THREAD {
        return process.threads.current();
    }
    match &*process.handles.get(handle)? {
        Object::Thread(thread) => Ok(thread.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

fn thread_for(handle: Handle, rights: u32) -> Result<Arc<Thread>, NtStatus> {
    let thread = thread_of(handle)?;
    expect_rights(handle, rights)?;
    Ok(thread)
}

pub(super) fn open(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    client: User<ClientId>,
) -> Reply {
    let name = Name::read(attributes)?;
    let client = client.read()?;
    let process = Process::current();
    let thread = Session::current()
        .thread(client.thread as u32)
        .ok_or(NtStatus::INVALID_CID)?;
    let id = thread.id();
    let object = Arc::new(Object::Thread(thread));
    let access = drivers::handle_opened(Subject::Thread(id), allowed(&object, access)?);
    handle.write(process.handles.insert(object, access, name.is_inherited()))?;
    DONE
}

pub(crate) fn start_thread(
    process: &Arc<Process>,
    routine: u64,
    argument: u64,
) -> Result<Arc<Thread>, NtStatus> {
    let headers = process.program.headers();
    let new = NewThread {
        start: Start { routine, argument },
        stack_reserve: headers.stack_reserve as usize,
        stack_commit: headers.stack_commit as usize,
        is_suspended: false,
    };
    process.within(move |_| Process::current().threads.spawn(new))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    process: Handle,
    routine: u64,
    argument: u64,
    flags: u32,
    _zero_bits: u64,
    stack_commit: u64,
    stack_reserve: u64,
    list: User<u64>,
) -> Reply {
    let name = Name::read(attributes)?;
    let process = process_for(process, right::PROCESS_CREATE_THREAD)?;
    let headers = process.program.headers();
    let or_default = |given: u64, declared: u64, fallback: u64| match (given, declared) {
        (0, 0) => fallback as usize,
        (0, declared) => declared as usize,
        (given, _) => given as usize,
    };
    let new = NewThread {
        start: Start { routine, argument },
        stack_reserve: or_default(stack_reserve, headers.stack_reserve, DEFAULT_STACK_RESERVE),
        stack_commit: or_default(stack_commit, headers.stack_commit, DEFAULT_STACK_COMMIT),
        is_suspended: flags & CREATE_SUSPENDED != 0 || drivers::wants_threads(),
    };
    let thread = process.within(move |_| Process::current().threads.spawn(new))?;
    if drivers::wants_threads() {
        drivers::thread_begins(process.id(), thread.id());
        if flags & CREATE_SUSPENDED == 0 {
            thread.resume();
        }
    }
    if flags & HIDE_FROM_DEBUGGER != 0 {
        thread.hide_from_debugger();
    }
    if let Some(list) = list.given() {
        let len = list.read()?;
        for at in (8..len).step_by(32) {
            let [attribute, _, value, _] = User::<[u64; 4]>::new(list.address() + at).read()?;
            match attribute & ATTRIBUTE_NUMBER {
                ATTRIBUTE_CLIENT_ID => User::new(value).write(thread.client)?,
                ATTRIBUTE_TEB => User::new(value).write(thread.teb)?,
                other => tracing::debug!(other, "unknown thread attribute"),
            }
        }
    }
    let object = Arc::new(Object::Thread(thread));
    let handles = &Process::current().handles;
    handle.write(handles.insert(object, access, name.is_inherited()))?;
    DONE
}

pub(super) fn terminate(handle: Handle, status: NtStatusArgument) -> Reply {
    let thread = if handle.is_null() {
        Process::current().threads.current()?
    } else {
        thread_for(handle, right::THREAD_TERMINATE)?
    };
    if thread.id() != current_thread_id() {
        thread.terminate(status.0);
        return DONE;
    }
    thread.set_exit_status(status.0);
    debugging::tell_thread_end(&thread);
    drop(thread);
    unsafe { leave_guest() }
}

pub(super) fn suspend(handle: Handle, previous: User<u32>) -> Reply {
    let before = thread_of(handle)?.suspend();
    if let Some(previous) = previous.given() {
        previous.write(before)?;
    }
    DONE
}

pub(super) fn create_holding(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    thread: Handle,
    _reserved: u32,
) -> Reply {
    let held = Held::Thread(thread_of(thread)?);
    super::sync::create(handle, access, attributes, |_| {
        Ok(Object::Holding(Holding::new(held)))
    })
}

pub(super) fn change_state(holding: Handle, thread: Handle, change: u32) -> Reply {
    super::process::change_holding(holding, &Held::Thread(thread_of(thread)?), change)
}

fn copy_context(from: &Context, to: &mut Context, wanted: u32) {
    let has = |part: u32| wanted & part & !context_flags::AMD64 != 0;
    if has(context_flags::CONTROL) {
        (to.rip, to.rsp, to.eflags) = (from.rip, from.rsp, from.eflags);
        (to.cs, to.ss) = (from.cs, from.ss);
    }
    if has(context_flags::INTEGER) {
        (to.rax, to.rcx, to.rdx, to.rbx) = (from.rax, from.rcx, from.rdx, from.rbx);
        (to.rbp, to.rsi, to.rdi) = (from.rbp, from.rsi, from.rdi);
        (to.r8, to.r9, to.r10, to.r11) = (from.r8, from.r9, from.r10, from.r11);
        (to.r12, to.r13, to.r14, to.r15) = (from.r12, from.r13, from.r14, from.r15);
    }
    if has(context_flags::FLOATING_POINT) {
        to.floating = from.floating;
        to.mxcsr = from.mxcsr;
    }
    if has(context_flags::SEGMENTS) {
        (to.ds, to.es, to.fs, to.gs) = (from.ds, from.es, from.fs, from.gs);
    }
    if has(context_flags::DEBUG_REGISTERS) {
        to.debug = from.debug;
    }
}

pub(super) fn get_context(handle: Handle, to: User<Context>) -> Reply {
    let mut context = to.read()?;
    let wanted = context.flags;
    let thread = thread_for(handle, right::THREAD_GET_CONTEXT)?;
    if thread.id() == current_thread_id() {
        let own = crate::cpu::own_context().ok_or(NtStatus::UNSUCCESSFUL)?;
        copy_context(&own, &mut context, wanted);
    } else {
        let vectors = thread.with_context(false, |held, vectors| {
            copy_context(held, &mut context, wanted);
            vectors.map_or(Vectors::INITIAL, |vectors| *vectors)
        })?;
        vectors.put_behind(to, wanted)?;
    }
    to.write(context)?;
    DONE
}

pub(super) fn set_context(handle: Handle, from: User<Context>) -> Reply {
    let context = from.read()?;
    let thread = thread_for(handle, right::THREAD_SET_CONTEXT)?;
    tracing::debug!(
        thread = thread.id() / 8,
        flags = format_args!("{:x}", context.flags),
        debug = format_args!("{:x?}", context.debug),
    );
    if thread.id() == current_thread_id() {
        let mut own = crate::cpu::own_context().ok_or(NtStatus::UNSUCCESSFUL)?;
        copy_context(&context, &mut own, context.flags);
        thread.set_debug(own.debug);
        drop(thread);
        unsafe { crate::cpu::resume(&own, None) }
    }
    let vectors = Vectors::behind(from, context.flags)?;
    thread.with_context(true, |held, held_vectors| {
        copy_context(&context, held, context.flags);
        if let (Some(vectors), Some(held)) = (vectors, held_vectors) {
            *held = vectors;
        }
    })?;
    DONE
}

pub(super) fn queue_apc(
    handle: Handle,
    routine: u64,
    first: u64,
    second: u64,
    third: u64,
) -> Reply {
    let thread = thread_for(handle, right::THREAD_SET_CONTEXT)?;
    thread.queue_apc(Apc::new(routine, [first, second, third]))?;
    DONE
}

pub(super) fn queue_apc_extended(
    handle: Handle,
    reserve: u64,
    routine: u64,
    first: u64,
    second: u64,
    third: u64,
) -> Reply {
    const SPECIAL: u64 = 1;
    let flags = if reserve == SPECIAL { apc::SPECIAL } else { 0 };
    queue_apc_with_flags(handle, 0, flags, routine, first, second, third)
}

mod apc {
    pub(super) const SPECIAL: u32 = 0x1;
    pub(super) const TAKES_CONTEXT: u32 = 0x1_0000;
}

pub(super) fn queue_apc_with_flags(
    handle: Handle,
    _reserve: u64,
    flags: u32,
    routine: u64,
    first: u64,
    second: u64,
    third: u64,
) -> Reply {
    if flags & !(apc::SPECIAL | apc::TAKES_CONTEXT) != 0 {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let thread = thread_for(handle, right::THREAD_SET_CONTEXT)?;
    thread.queue_apc(Apc {
        is_special: flags & apc::SPECIAL != 0,
        takes_context: flags & apc::TAKES_CONTEXT != 0,
        ..Apc::new(routine, [first, second, third])
    })?;
    DONE
}

pub(super) fn resume(handle: Handle, previous: User<u32>) -> Reply {
    let before = thread_of(handle)?.resume();
    if let Some(previous) = previous.given() {
        previous.write(before)?;
    }
    DONE
}

pub(super) fn alert_by_id(id: u64) -> Reply {
    Process::current()
        .threads
        .get(id as u32)
        .ok_or(NtStatus::INVALID_CID)?
        .alert();
    DONE
}

pub(super) fn alert_by_id_extended(id: u64, _lock: u64) -> Reply {
    alert_by_id(id)
}

pub(super) fn alert_several(ids: User<u64>, count: u32, _boost: u64, _priority: u32) -> Reply {
    for index in 0..count as usize {
        let _ = alert_by_id(ids.at(index).read()?);
    }
    DONE
}

pub(super) fn wait_for_alert(_address: u64, timeout: User<i64>) -> Reply {
    let deadline = deadline(timeout)?;
    Ok(Process::current()
        .threads
        .current()?
        .wait_for_alert(deadline))
}

pub(super) fn delay(Flag(is_alertable): Flag, interval: User<i64>) -> Reply {
    let ticks = interval.read()?;
    if ticks == 0 {
        rustix::thread::sched_yield();
        if !is_alertable {
            return DONE;
        }
    }
    let deadline = if ticks == i64::MIN {
        Deadline::Never
    } else {
        Deadline::from_ticks(ticks)
    };
    if is_alertable {
        let waited = wait_for(&[], false, deadline, true)?;
        return Ok(match waited {
            NtStatus::TIMEOUT => NtStatus::SUCCESS,
            status => status,
        });
    }
    let (clock, at) = match deadline {
        Deadline::Monotonic(at) => (ClockId::Monotonic, at),
        Deadline::Realtime(at) => (ClockId::Realtime, at),
        Deadline::Never => (ClockId::Monotonic, i64::MAX as u64),
    };
    let at = Timespec {
        tv_sec: (at / 1_000_000_000) as i64,
        tv_nsec: (at % 1_000_000_000) as i64,
    };
    while blocked(|| clock_nanosleep_absolute(clock, &at)) == Err(rustix::io::Errno::INTR) {}
    DONE
}

fn zero_slot(slot: u32) -> Result<(), NtStatus> {
    const EXPANSION_LIMIT: u32 = 1024;
    if slot >= teb::TLS_SLOT_COUNT + EXPANSION_LIMIT {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let process = Process::current();
    for thread in process.threads.all() {
        if process.narrow.is_some() {
            narrow::zero_slot(thread.teb, slot)?;
        } else if slot < teb::TLS_SLOT_COUNT {
            let at = thread.teb + teb::TLS_SLOTS as u64;
            User::<u64>::new(at).at(slot as usize).write(0)?;
        } else {
            let slots = User::<u64>::new(thread.teb + teb::TLS_EXPANSION as u64).read()?;
            if let Some(slots) = User::<u64>::new(slots).given() {
                slots.at((slot - teb::TLS_SLOT_COUNT) as usize).write(0)?;
            }
        }
    }
    Ok(())
}

pub(super) fn test_alert() -> Reply {
    if Process::current().threads.current()?.has_apcs() {
        crate::cpu::deliver_apcs();
    }
    DONE
}

pub(super) fn yield_execution() -> Reply {
    rustix::thread::sched_yield();
    DONE
}

fn read_teb(thread: &Thread, request: User<[u64; 2]>) -> Reply {
    let [to, part] = request.read()?;
    let (offset, len) = (part as u32, (part >> 32) as u32);
    let process = Session::current()
        .process(thread.client.process as u32)
        .ok_or(NtStatus::INVALID_CID)?;
    let mut bytes = vec![0; len as usize];
    super::memory::copy_from(&process, thread.teb + u64::from(offset), &mut bytes)?;
    User::new(to).write_all(&bytes)?;
    DONE
}

pub(super) fn query(
    handle: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    room::check(to, len.into(), alignment_of_answer(class, len))?;
    room::touch_len(returned)?;
    let thread = thread_of(handle)?;
    if matches!(class, TEB_CONTENTS | TEB_CONTENTS_AT_ONCE) {
        return read_teb(&thread, to.cast());
    }
    if class == NARROW_REGISTERS {
        narrow::read_registers(&thread, to.cast())?;
        return DONE;
    }
    let status = thread.exit_status();
    let settings = thread.settings();
    let all = Topology::current().processors();
    let priority = (thread.process_priority() + settings.priority).max(0) as u32;
    let fields = match class {
        BASIC => Fields::default()
            .half(status)
            .word(thread.teb)
            .word(thread.client.process)
            .word(thread.client.thread)
            .word(settings.processors.unwrap_or(all))
            .half(priority)
            .half(settings.priority as u32),
        TIMES => {
            let counters = Counters::of_thread(&thread);
            Fields::default()
                .word(thread.created as u64)
                .word(if status == STILL_ACTIVE {
                    0
                } else {
                    system_time() as u64
                })
                .word(counters.kernel)
                .word(counters.user)
        }
        AFFINITY => Fields::default().word(settings.processors.unwrap_or(all)),
        GROUP_AFFINITY | ACTUAL_GROUP_AFFINITY => Fields::default()
            .word(settings.processors.unwrap_or(all))
            .word(0),
        IDEAL_PROCESSOR_EXTENDED => Fields::default()
            .short(0)
            .byte(settings.ideal_processor)
            .byte(0),
        QUERY_START_ADDRESS => Fields::default().word(thread.start_address()),
        PERFORMANCE_COUNT => Fields::default().word(0),
        IS_LAST => {
            let is_last = Process::current().threads.len() == 1;
            Fields::default().half(is_last.into())
        }
        PRIORITY_BOOST
        | IS_IO_PENDING
        | BREAKS_ON_TERMINATION
        | DYNAMIC_CODE_POLICY
        | CASE_SENSITIVITY => Fields::default().half(0),
        HIDDEN => Fields::default().byte(thread.is_hidden_from_debugger().into()),
        IS_TERMINATED => Fields::default().half((status != STILL_ACTIVE).into()),
        CYCLES => {
            let counters = Counters::of_thread(&thread);
            Fields::default()
                .word(counters.cycles())
                .word(unsafe { std::arch::x86_64::_rdtsc() })
        }
        IO_PRIORITY | EFFECTIVE_IO_PRIORITY => Fields::default().half(NORMAL_IO_PRIORITY),
        PAGE_PRIORITY | EFFECTIVE_PAGE_PRIORITY => Fields::default().half(NORMAL_PAGE_PRIORITY),
        ACTUAL_BASE_PRIORITY => Fields::default().half(priority),
        SUSPEND_COUNT => Fields::default().half(thread.suspend_count()),
        DESCRIPTION => super::object::named(to, 16, &settings.description),
        SELECTED_CPU_SETS => Fields::default(),
        POWER_THROTTLING => Fields::default().half(1).half(0).half(0),
        SUBSYSTEM => Fields::default().half(0),
        WORK_ON_BEHALF => Fields::default().word(0),
        class => {
            tracing::warn!(class, "unknown thread information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    if matches!(class, DESCRIPTION | SELECTED_CPU_SETS) {
        return fields.reply(to, len, returned);
    }
    fields.reply_exactly(to, len, returned)
}

const TIMES: u32 = 1;
const PRIORITY: u32 = 2;
const BASE_PRIORITY: u32 = 3;
const IMPERSONATION_TOKEN: u32 = 5;
const SET_START_ADDRESS: u32 = 9;
const ZERO_SLOT: u32 = 10;
const PERFORMANCE_COUNT: u32 = 11;
const IDEAL_PROCESSOR: u32 = 13;
const PRIORITY_BOOST: u32 = 14;
const IS_IO_PENDING: u32 = 16;
const BREAKS_ON_TERMINATION: u32 = 18;
const IO_PRIORITY: u32 = 22;
const CYCLES: u32 = 23;
const PAGE_PRIORITY: u32 = 24;
const ACTUAL_BASE_PRIORITY: u32 = 25;
const GROUP_AFFINITY: u32 = 30;
const IDEAL_PROCESSOR_EXTENDED: u32 = 33;
const SUSPEND_COUNT: u32 = 35;
const DESCRIPTION: u32 = 38;
const SELECTED_CPU_SETS: u32 = 39;
const ACTUAL_GROUP_AFFINITY: u32 = 41;
const DYNAMIC_CODE_POLICY: u32 = 42;
const CASE_SENSITIVITY: u32 = 43;
const WORK_ON_BEHALF: u32 = 44;
const SUBSYSTEM: u32 = 45;
const REPORTS_ERRORS: u32 = 46;
const POWER_THROTTLING: u32 = 49;
const STRONGER_HANDLE_CHECKS: u32 = 53;
const EFFECTIVE_IO_PRIORITY: u32 = 54;
const EFFECTIVE_PAGE_PRIORITY: u32 = 55;
const LOCK_OWNERSHIP: u32 = 56;

const NORMAL_IO_PRIORITY: u32 = 2;
const NORMAL_PAGE_PRIORITY: u32 = 5;

fn len_to_set(class: u32) -> Option<u32> {
    Some(match class {
        HIDDEN => 0,
        PRIORITY
        | BASE_PRIORITY
        | IDEAL_PROCESSOR
        | IO_PRIORITY
        | PAGE_PRIORITY
        | ACTUAL_BASE_PRIORITY
        | BREAKS_ON_TERMINATION
        | IDEAL_PROCESSOR_EXTENDED
        | ZERO_SLOT => 4,
        AFFINITY | IMPERSONATION_TOKEN | SET_START_ADDRESS => 8,
        GROUP_AFFINITY => 16,
        _ => return None,
    })
}

fn alignment_of_answer(class: u32, len: u32) -> u64 {
    match class {
        DESCRIPTION => 8,
        _ if len < 4 => 1,
        _ => 4,
    }
}

fn alignment_of_setting(class: u32) -> u64 {
    const POINTERS: [u32; 6] = [4, 30, 34, DESCRIPTION, 48, 56];
    const BYTES: [u32; 2] = [7, 32];
    match class {
        class if POINTERS.contains(&class) => 8,
        class if BYTES.contains(&class) => 1,
        _ => 4,
    }
}

pub(super) fn set(handle: Handle, class: u32, from: User<u32>, len: u32) -> Reply {
    room::check(from.cast(), len.into(), alignment_of_setting(class))?;
    if len_to_set(class).is_some_and(|wanted| wanted != len) {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let thread = thread_of(handle)?;
    match class {
        HIDDEN => thread.hide_from_debugger(),
        NARROW_REGISTERS => narrow::write_registers(&thread, from.cast())?,
        STORAGE_ADDRESS => {
            let address = from.cast::<u64>().read()?;
            if Process::current().narrow.is_some() {
                let block = narrow::thread_block(thread.teb);
                let field = block + narrow_teb::THREAD_LOCAL_STORAGE as u64;
                User::new(field).write(address as u32)?;
            } else {
                User::new(thread.teb + teb::THREAD_LOCAL_STORAGE as u64).write(address)?;
            }
        }
        ZERO_SLOT => zero_slot(from.read()?)?,
        IMPERSONATION_TOKEN => {
            let token = from.cast::<Handle>().read()?;
            let token = if token.is_null() {
                None
            } else {
                let object = Process::current().handles.get(token)?;
                object.expect::<Token>()?;
                Some(object)
            };
            thread.impersonate(token);
        }
        PRIORITY => {
            let priority = from.cast::<i32>().read()?;
            thread.set_priority(priority - thread.process_priority());
        }
        BASE_PRIORITY => thread.set_priority(from.cast().read()?),
        AFFINITY => {
            thread.set_processors(from.cast().read()?)?;
        }
        GROUP_AFFINITY => {
            thread.set_processors(from.cast().read()?)?;
        }
        IDEAL_PROCESSOR => {
            let before = thread.set_ideal_processor(from.read()? as u8);
            return Ok(NtStatus(before.into()));
        }
        IDEAL_PROCESSOR_EXTENDED => {
            let number = from.cast::<[u8; 4]>();
            let [group_low, group_high, processor, reserved] = number.read()?;
            let before = thread.set_ideal_processor(processor);
            number.write([group_low, group_high, before, reserved])?;
        }
        DESCRIPTION => thread.describe(read_text(from.cast())?),
        SET_START_ADDRESS
        | PRIORITY_BOOST
        | BREAKS_ON_TERMINATION
        | IO_PRIORITY
        | PAGE_PRIORITY
        | ACTUAL_BASE_PRIORITY
        | SELECTED_CPU_SETS
        | DYNAMIC_CODE_POLICY
        | CASE_SENSITIVITY
        | WORK_ON_BEHALF
        | REPORTS_ERRORS
        | POWER_THROTTLING
        | STRONGER_HANDLE_CHECKS
        | LOCK_OWNERSHIP => {
            tracing::trace!(class, "thread setting has no effect");
        }
        class => {
            tracing::warn!(class, "unknown thread setting");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    }
    DONE
}

pub(super) fn impersonate_thread(server: Handle, client: Handle, quality: User<u32>) -> Reply {
    let [_, level] = quality.cast::<[u32; 2]>().read()?;
    let client = thread_of(client)?;
    let token = match client.impersonated() {
        Some(token) => token,
        None => Session::current()
            .process(client.client.process as u32)
            .ok_or(NtStatus::INVALID_CID)?
            .token(),
    };
    let token = token
        .expect::<Token>()?
        .duplicate(TokenKind::Impersonation(level));
    thread_of(server)?.impersonate(Some(Arc::new(Object::Token(token))));
    DONE
}

pub(super) fn alert_wait(handle: Handle) -> Reply {
    thread_of(handle)?.alert_wait()?;
    DONE
}

pub(super) fn alert_and_resume(handle: Handle, previous: User<u32>) -> Reply {
    thread_of(handle)?.alert_wait()?;
    resume(handle, previous)
}

pub(super) fn processor_number() -> u32 {
    Topology::current().processor_in_use()
}

pub(super) fn processor_number_extended(to: User<[u8; 4]>) -> Reply {
    to.write([0, 0, processor_number() as u8, 0])?;
    DONE
}
