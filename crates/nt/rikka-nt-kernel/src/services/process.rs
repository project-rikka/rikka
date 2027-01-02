use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use rikka_nt_abi::layout::{narrow_teb, parameters, peb, teb};
use rikka_nt_abi::{
    ClientId, Context, ExceptionRecord, Handle, NtStatus, ObjectAttributes, context_flags,
};
use rikka_nt_protection::Protection;
use rikka_nt_shared::on_server;

use super::arguments::{DONE, Flag, Reply};
use super::birth::{Report, program_at};
use super::debug::debugger_of;
use super::fields::Fields;
use super::job::job_of;
use super::memory::highest_for;
use super::object::{process_for, process_of};
use super::room;
use super::section::image_information;
use super::system::processes::{Counters, Transfers};
use super::thread::thread_of;
use crate::access::right;
use crate::cpu::{Delivery, User, Vectors, copy_in, dispatch_exception, resume};
use crate::debugging::{self, Debugged};
use crate::drivers::{self, Subject};
use crate::files::{Location, locate};
use crate::memory::{Bounds, Placement, Protect, Reservation};
use crate::narrow::{self, Width};
use crate::objects::{HandleTable, Held, Holding, Name, Object};
use crate::parts::Parts;
use crate::process::{Arrival, Birth, Born, PRIORITY_CLASS, Parameters, Process, begin};
use crate::security::{Token, TokenKind};
use crate::session::Session;
use crate::shared_data::{interrupt_time, system_time};
use crate::shielding::{allowed, expect_program};
use crate::thread::Thread;
use crate::topology::Topology;

const BASIC: u32 = 0;
const VIRTUAL_MACHINE: u32 = 19;
const JOB_MEMORY: u32 = 69;
const QUOTA_LIMITS: u32 = 1;
const IO_COUNTERS: u32 = 2;
const MEMORY_COUNTERS: u32 = 3;
const AFFINITY: u32 = 21;
const PRIORITY_BOOST: u32 = 22;
const PRIORITY_CLASS_EXTENDED: u32 = 108;
const BREAKS_ON_TERMINATION: u32 = 29;
const IO_PRIORITY: u32 = 33;
const EXECUTE_FLAGS: u32 = 34;
const CYCLES: u32 = 38;
const PAGE_PRIORITY: u32 = 39;
const ALLOCATION_MODE: u32 = 46;
const GROUPS: u32 = 47;
const CONSOLE_HOST: u32 = 49;
const WINDOW: u32 = 50;
const HANDLES: u32 = 51;
const KEEP_ALIVE: u32 = 55;
const PROTECTION: u32 = 61;
const TELEMETRY: u32 = 64;
const CPU_SETS: u32 = 66;
const ALLOWED_CPU_SETS: u32 = 67;
const IS_PRIVATE: u32 = 70;
const CHILD_POLICY: u32 = 73;
const SUBSYSTEM: u32 = 75;
const POWER_THROTTLING: u32 = 77;
const CALL_FILTER: u32 = 79;
const WRITABLE_CODE: u32 = 86;
const UPTIME: u32 = 88;
const SEQUENCE_NUMBER: u32 = 92;
const SECURITY_DOMAIN: u32 = 94;
const LEAP_SECONDS: u32 = 97;
const EFFECTIVE_IO_PRIORITY: u32 = 110;
const EFFECTIVE_PAGE_PRIORITY: u32 = 111;
const DEBUG_PORT: u32 = 7;
const ACCESS_TOKEN: u32 = 9;
const HARD_ERROR_MODE: u32 = 12;
const MITIGATION_POLICY: u32 = 52;
const DEVICE_MAP: u32 = 23;
const WOW64: u32 = 26;
const DEBUG_OBJECT: u32 = 30;
const DEBUG_FLAGS: u32 = 31;
const COOKIE: u32 = 36;
const IMAGE: u32 = 37;
const NORMAL_PRIORITY_CLASS: u8 = 2;
const NORMAL_IO_PRIORITY: u32 = 2;
const NORMAL_PAGE_PRIORITY: u32 = 5;
const EXECUTES_ONLY_CODE: u32 = 0x4d;
const QUOTA_LIMITS_LEN: usize = 0x30;
const MEMORY_COUNTERS_LEN: usize = 0x58;
const ALL_ACCESS: u32 = 0x1f_ffff;
const TIMES: u32 = 4;
const HANDLE_COUNT: u32 = 20;
const HANDLE_NUMBERS: u32 = 58;
const SESSION: u32 = 24;
const IMAGE_NAME: u32 = 27;
const WIN32_IMAGE_NAME: u32 = 43;
const COMMAND_LINE: u32 = 60;
const THREAD_STORAGE: u32 = 35;
const INSTRUMENTATION_CALLBACK: u32 = 40;
const THREAD_STACK: u32 = 41;
const REPLACE_INDEX: u32 = 0;
const REPLACE_VECTOR: u32 = 1;
const STORAGE_ASSIGNED: u64 = 2;

const SCHEDULER_SHARED_DATA: u32 = 112;

mod hint {
    use super::{EXECUTE_FLAGS, QUOTA_LIMITS};

    const BASE_PRIORITY: u32 = 5;
    const RAISED_PRIORITY: u32 = 6;
    const FOREGROUND: u32 = 25;
    const HANDLE_TRACING: u32 = 32;
    const AFFINITY_UPDATE: u32 = 45;
    const MITIGATION_POLICY: u32 = 52;
    const FUNCTION_TABLES: u32 = 53;
    const HANDLE_CHECKING: u32 = 54;
    const WORKING_SET_CONTROL: u32 = 57;
    const MEMORY_EXHAUSTION: u32 = 62;
    const FAULT_INFORMATION: u32 = 63;
    const DEFAULT_PROCESSORS: u32 = 66;
    const ALLOWED_PROCESSORS: u32 = 67;
    const RAISES_ON_BAD_CLOSE: u32 = 71;
    const HIGH_GRAPHICS_PRIORITY: u32 = 74;
    const ACTIVITY_THROTTLING: u32 = 78;
    const RESOURCE_MANAGEMENT: u32 = 91;
    const ENERGY_TRACKING: u32 = 82;

    pub(super) const ALL: &[u32] = &[
        QUOTA_LIMITS,
        EXECUTE_FLAGS,
        BASE_PRIORITY,
        FUNCTION_TABLES,
        ENERGY_TRACKING,
        RAISED_PRIORITY,
        FOREGROUND,
        HANDLE_TRACING,
        AFFINITY_UPDATE,
        MITIGATION_POLICY,
        HANDLE_CHECKING,
        WORKING_SET_CONTROL,
        MEMORY_EXHAUSTION,
        FAULT_INFORMATION,
        DEFAULT_PROCESSORS,
        ALLOWED_PROCESSORS,
        RAISES_ON_BAD_CLOSE,
        HIGH_GRAPHICS_PRIORITY,
        ACTIVITY_THROTTLING,
        RESOURCE_MANAGEMENT,
    ];
}

fn alignment_of_answer(class: u32) -> u64 {
    const BYTES: [u32; 5] = [PRIORITY_CLASS, 61, 70, 74, 87];
    const POINTERS: [u32; 4] = [65, SEQUENCE_NUMBER, SECURITY_DOMAIN, 115];
    match class {
        GROUPS => 2,
        class if BYTES.contains(&class) => 1,
        class if POINTERS.contains(&class) => 8,
        _ => 4,
    }
}

fn processors_of(process: &Process) -> u64 {
    let chosen = process.settings.remembered(AFFINITY);
    let chosen = chosen.and_then(|mask| Some(u64::from_le_bytes(mask.try_into().ok()?)));
    chosen.unwrap_or(Topology::current().processors())
}

fn exact_lens(class: u32) -> Option<&'static [u32]> {
    Some(match class {
        IS_PRIVATE | PROTECTION => &[1],
        PRIORITY_CLASS => &[2],
        CHILD_POLICY => &[3],
        ALLOCATION_MODE
        | BREAKS_ON_TERMINATION
        | COOKIE
        | DEBUG_FLAGS
        | EFFECTIVE_IO_PRIORITY
        | EFFECTIVE_PAGE_PRIORITY
        | EXECUTE_FLAGS
        | HARD_ERROR_MODE
        | IO_PRIORITY
        | PAGE_PRIORITY
        | PRIORITY_BOOST
        | SESSION
        | SUBSYSTEM
        | VIRTUAL_MACHINE => &[4],
        HANDLE_COUNT => &[4, 8],
        CALL_FILTER | CONSOLE_HOST | DEBUG_OBJECT | DEBUG_PORT | KEEP_ALIVE | LEAP_SECONDS
        | MITIGATION_POLICY | SECURITY_DOMAIN | SEQUENCE_NUMBER | WOW64 => &[8],
        POWER_THROTTLING => &[0xc],
        CYCLES => &[0x10],
        TIMES => &[0x20],
        JOB_MEMORY => &[0x28],
        BASIC => &[0x30, 0x40],
        IO_COUNTERS => &[0x30],
        AFFINITY => &[8],
        IMAGE => &[0x40],
        _ => return None,
    })
}

pub(super) fn query(
    process: Handle,
    class: u32,
    to: User<u8>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    room::check(to, len.into(), alignment_of_answer(class))?;
    room::touch_len(returned)?;
    if exact_lens(class).is_some_and(|lens| !lens.contains(&len)) {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let process = process_of(process)?;
    let remembered = process.settings.remembered(class);
    if let Some(value) = remembered.filter(|_| REMEMBERED.contains(&class)) {
        return Fields::default().bytes(&value).reply(to, len, returned);
    }
    let fields = match class {
        BASIC => {
            const EXTENDED_LEN: u64 = 0x40;
            let start = if u64::from(len) == EXTENDED_LEN {
                Fields::default().word(EXTENDED_LEN)
            } else {
                Fields::default()
            };
            let basic = start
                .half(process.exit_status())
                .word(process.peb)
                .word(processors_of(&process))
                .half(process.settings.base_priority() as u32)
                .word(process.id().into())
                .word(process.parent.into());
            if u64::from(len) == EXTENDED_LEN {
                const IS_PROTECTED: u64 = 1 << 0;
                const IS_NARROW: u64 = 1 << 1;
                let flag = |is_set: bool, flag: u64| if is_set { flag } else { 0 };
                let is_protected = flag(process.protection.is_some(), IS_PROTECTED);
                basic.word(is_protected | flag(process.narrow.is_some(), IS_NARROW))
            } else {
                basic
            }
        }
        QUOTA_LIMITS => {
            const LEAST: u64 = 0x3_2000;
            const MOST: u64 = 0x15_9000;
            let limits = Fields::default()
                .word(u64::MAX)
                .word(u64::MAX)
                .word(LEAST)
                .word(MOST)
                .word(u64::MAX)
                .word(u64::MAX);
            if len as usize == QUOTA_LIMITS_LEN {
                limits
            } else {
                limits.word(0).word(0).word(0).word(0).word(0)
            }
        }
        IO_COUNTERS => Transfers::of([&*process]).put(Fields::default()),
        MEMORY_COUNTERS => {
            let counters = Counters::of(&process);
            let mut bytes = counters
                .memory(Fields::default())
                .word(counters.private)
                .word(0)
                .into_bytes();
            bytes.truncate((len as usize).max(MEMORY_COUNTERS_LEN));
            Fields::default().bytes(&bytes)
        }
        PRIORITY_CLASS => Fields::default().byte(0).byte(NORMAL_PRIORITY_CLASS),
        AFFINITY => Fields::default().word(processors_of(&process)),
        PRIORITY_BOOST | BREAKS_ON_TERMINATION | ALLOCATION_MODE | SUBSYSTEM | WRITABLE_CODE => {
            Fields::default().half(0)
        }
        IO_PRIORITY | EFFECTIVE_IO_PRIORITY => Fields::default().half(NORMAL_IO_PRIORITY),
        PAGE_PRIORITY | EFFECTIVE_PAGE_PRIORITY => Fields::default().half(NORMAL_PAGE_PRIORITY),
        EXECUTE_FLAGS => Fields::default().half(EXECUTES_ONLY_CODE),
        CYCLES => {
            let cycles = Counters::of(&process).cycles();
            Fields::default().word(cycles).word(cycles)
        }
        GROUPS => Fields::default().short(0),
        VIRTUAL_MACHINE => Fields::default().half(0),
        JOB_MEMORY => {
            const NO_LIMIT: u64 = u64::MAX;
            let counters = Counters::of(&process);
            Fields::default()
                .word(0)
                .word(counters.private)
                .word(counters.private)
                .word(NO_LIMIT)
                .word(NO_LIMIT)
        }
        CONSOLE_HOST => Fields::default().word(process.console_host.load(Ordering::Acquire)),
        SECURITY_DOMAIN | KEEP_ALIVE | LEAP_SECONDS => Fields::default().word(0),
        HANDLES => {
            let handles = process.handles.list();
            let header = Fields::default().word(handles.len() as u64).word(0);
            handles
                .into_iter()
                .fold(header, |fields, (handle, object, access, is_inherited)| {
                    fields
                        .word(handle.0)
                        .word(1)
                        .word(Arc::strong_count(&object) as u64)
                        .half(access)
                        .half(object.kind_index().into())
                        .half(if is_inherited { 2 } else { 0 })
                        .half(0)
                })
        }
        IS_PRIVATE => Fields::default().byte(0),
        PROTECTION => {
            let protection = process.protection.map_or(0, Protection::to_byte);
            Fields::default().byte(protection)
        }
        TELEMETRY => telemetry(&process),
        CPU_SETS | ALLOWED_CPU_SETS => Fields::default(),
        CHILD_POLICY => Fields::default().byte(0).byte(0).byte(0),
        POWER_THROTTLING => Fields::default().half(1).half(0).half(0),
        CALL_FILTER => Fields::default().half(0).half(0),
        UPTIME => {
            let age = (system_time() - process.created) as u64;
            Fields::default()
                .word(interrupt_time())
                .word(interrupt_time())
                .word(0)
                .word(age)
                .word(age)
                .word(0)
                .half(0)
        }
        SEQUENCE_NUMBER => Fields::default().word(process.id().into()),
        TIMES => {
            let counters = Counters::of(&process);
            Fields::default()
                .word(process.created as u64)
                .word(process.ended() as u64)
                .word(counters.kernel)
                .word(counters.user)
        }
        HANDLE_COUNT => {
            let count = process.handles.len() as u32;
            let present = Fields::default().half(count);
            if len as usize == size_of::<u32>() {
                present
            } else {
                present.half(count)
            }
        }
        HANDLE_NUMBERS => {
            let handles = process.handles.list();
            let numbers = handles.iter().map(|(handle, ..)| handle.0 as u32);
            let numbers = numbers.take(len as usize / size_of::<u32>());
            numbers.fold(Fields::default(), Fields::half)
        }
        SESSION => Fields::default().half(process.session()),
        IMAGE_NAME | WIN32_IMAGE_NAME => {
            let session = Session::current();
            let path = process.program.path();
            let name = if class == IMAGE_NAME {
                session.device_path(path)
            } else {
                session.dos_path(path)
            };
            super::object::named(to, 16, &name)
        }
        COMMAND_LINE => {
            let line = Beginning::of(&process)?.command_line()?;
            super::object::named(to, 16, &line)
        }
        WINDOW => Beginning::of(&process)?.window()?,
        DEBUG_PORT => {
            let is_debugged = process.debugged.debugger().is_some();
            Fields::default().word(if is_debugged { u64::MAX } else { 0 })
        }
        WOW64 => Fields::default().word(process.narrow.map_or(0, |narrow| narrow.peb)),
        DEBUG_OBJECT => {
            let Some(debugger) = process.debugged.debugger() else {
                Fields::default().word(0).reply(to, len, returned)?;
                return Err(NtStatus::PORT_NOT_SET);
            };
            let object = Object::Debugger(debugger);
            let handles = &Process::current().handles;
            let handle = handles.insert(Arc::new(object), ALL_ACCESS, false);
            Fields::default().word(handle.0)
        }
        DEBUG_FLAGS => Fields::default().half(process.debugged.is_inherited().into()),
        DEVICE_MAP => {
            let kinds = Session::current().drives.kinds();
            let mask = (0..).zip(&kinds).fold(0, |mask, (drive, kind)| {
                mask | u32::from(*kind != 0) << drive
            });
            Fields::default().half(mask).bytes(&kinds)
        }
        HARD_ERROR_MODE => Fields::default().half(1),
        MITIGATION_POLICY => {
            let policy = to.cast::<u32>().read()?;
            Fields::default().half(policy).half(0)
        }
        COOKIE => Fields::default().half(process.cookie),
        IMAGE => image_information(&process.program),
        class => {
            tracing::warn!(class, "unknown process information");
            return Err(NtStatus::INVALID_INFO_CLASS);
        }
    };
    match fields.reply(to, len, returned) {
        Err(NtStatus::INFO_LENGTH_MISMATCH) if class == GROUPS => Err(NtStatus::BUFFER_TOO_SMALL),
        reply => reply,
    }
}

fn storage_of(thread: &Thread, width: Width) -> u64 {
    match width {
        Width::Narrow => narrow::thread_block(thread.teb) + narrow_teb::THREAD_LOCAL_STORAGE as u64,
        Width::Wide => thread.teb + teb::THREAD_LOCAL_STORAGE as u64,
    }
}

fn replace_thread_storage(from: User<u8>) -> Reply {
    const IS_NARROW: u32 = 1;
    let [flags, operation, count, index] = from.cast::<[u32; 4]>().read()?;
    let pointers = if flags & IS_NARROW != 0 {
        Width::Narrow
    } else {
        Width::Wide
    };
    let entries = from.byte_offset(16).cast::<[u64; 3]>();
    let mut position = 0;
    for thread in Process::current().threads.all() {
        let vector = storage_of(&thread, pointers);
        let old = pointers.read(vector)?;
        let has_begun = old != 0;
        if !has_begun || position == count as usize {
            continue;
        }
        let entry = entries.at(position);
        position += 1;
        let [_, new, _] = entry.read()?;
        let replaced = match operation {
            REPLACE_VECTOR if old == vector => {
                pointers.write(vector, new)?;
                0
            }
            REPLACE_VECTOR => {
                for slot in 0..index as usize {
                    let kept = pointers.read(pointers.slot(old, slot))?;
                    pointers.write(pointers.slot(new, slot), kept)?;
                }
                pointers.write(vector, new)?;
                old
            }
            REPLACE_INDEX => {
                let slot = pointers.slot(old, index as usize);
                let block = pointers.read(slot)?;
                pointers.write(slot, new)?;
                block
            }
            _ => return Err(NtStatus::INVALID_PARAMETER),
        };
        entry.write([STORAGE_ASSIGNED, replaced, thread.client.thread])?;
    }
    DONE
}

fn primary_token(handle: Handle) -> Result<Arc<Object>, NtStatus> {
    let object = Process::current().handles.get(handle)?;
    match object.expect::<Token>()?.kind {
        TokenKind::Primary => Ok(object),
        TokenKind::Impersonation(_) => Err(NtStatus::BAD_IMPERSONATION_LEVEL),
    }
}

const REMEMBERED: [u32; 9] = [
    HARD_ERROR_MODE,
    PRIORITY_CLASS,
    AFFINITY,
    PRIORITY_BOOST,
    BREAKS_ON_TERMINATION,
    IO_PRIORITY,
    PAGE_PRIORITY,
    ALLOCATION_MODE,
    POWER_THROTTLING,
];

fn reserve_stack(process: &Process, wish: User<u8>, len: u32) -> Reply {
    const PLAIN_LEN: u32 = 0x18;
    const EXTENDED_LEN: u32 = 0x28;
    let wish = match len {
        PLAIN_LEN => wish,
        EXTENDED_LEN => wish.byte_offset((EXTENDED_LEN - PLAIN_LEN) as usize),
        _ => return Err(NtStatus::INFO_LENGTH_MISMATCH),
    };
    if !process.is_current() {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    let wish = wish.cast::<u64>();
    let (stack_len, zero_bits) = (wish.read()?, wish.at(1).read()?);
    let placement = Placement::Anywhere {
        bounds: Bounds::up_to(highest_for(zero_bits)?),
        top_down: false,
    };
    let stack = process.memory.reserve(
        stack_len as usize,
        placement,
        Protect::READ_WRITE,
        Reservation::Memory,
    )?;
    wish.at(2).write(stack.start as u64)?;
    DONE
}

fn instrumentation(from: User<u8>, len: u32) -> Result<u64, NtStatus> {
    const FOR_WIDE_CODE: u32 = 0;
    const BARE_LEN: u32 = 8;
    const LEN: u32 = 0x10;
    let callback = match len {
        BARE_LEN => from.cast::<u64>().read()?,
        LEN => {
            let [version, reserved] = from.cast::<[u32; 2]>().read()?;
            if reserved != 0 {
                return Err(NtStatus::INVALID_PARAMETER);
            }
            if version != FOR_WIDE_CODE {
                return Err(NtStatus::REVISION_MISMATCH);
            }
            from.byte_offset(BARE_LEN as usize).cast::<u64>().read()?
        }
        _ => return Err(NtStatus::INFO_LENGTH_MISMATCH),
    };
    if !is_canonical(callback) {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    Ok(callback)
}

fn is_canonical(address: u64) -> bool {
    const UNUSED_BITS: u32 = 16;
    ((address << UNUSED_BITS) as i64 >> UNUSED_BITS) as u64 == address
}

fn instrument(process: &Process, from: User<u8>, len: u32) -> Reply {
    let callback = instrumentation(from, len)?;
    if !process.is_current() || process.narrow.is_some() {
        return Err(NtStatus::NOT_SUPPORTED);
    }
    crate::cpu::instrument(callback);
    DONE
}

fn set_priority_class(process: &Process, class: Vec<u8>) {
    process.settings.remember(PRIORITY_CLASS, class);
    let threads = process.threads.all();
    threads.iter().for_each(|thread| thread.apply_priority());
}

fn process_to_set(process: Handle, class: u32) -> Result<Arc<Process>, NtStatus> {
    match class {
        QUOTA_LIMITS => process_for(process, right::PROCESS_SET_QUOTA),
        CPU_SETS | ALLOWED_CPU_SETS => process_for(process, right::PROCESS_SET_INFORMATION)
            .or_else(|_| process_for(process, right::PROCESS_SET_LIMITED_INFORMATION)),
        _ => process_for(process, right::PROCESS_SET_INFORMATION),
    }
}

pub(super) fn set(process: Handle, class: u32, from: User<u8>, len: u32) -> Reply {
    let is_wrong = |lens: &[u32]| !lens.contains(&len);
    if REMEMBERED.contains(&class) && exact_lens(class).is_some_and(is_wrong) {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let process = process_to_set(process, class)?;
    match class {
        ACCESS_TOKEN => {
            let token = from.cast::<Handle>().read()?;
            process.set_token(primary_token(token)?);
            DONE
        }
        THREAD_STORAGE => replace_thread_storage(from),
        THREAD_STACK => reserve_stack(&process, from, len),
        DEBUG_FLAGS => {
            let is_inherited = from.cast::<u32>().read()? != 0;
            process.debugged.set_inherited(is_inherited);
            DONE
        }
        CONSOLE_HOST => {
            let host = from.cast::<u64>().read()?;
            process.console_host.store(host, Ordering::Release);
            DONE
        }
        AFFINITY => {
            let processors = from.cast::<u64>().read()? & Topology::current().processors();
            if processors == 0 {
                return Err(NtStatus::INVALID_PARAMETER);
            }
            for thread in process.threads.all() {
                thread.set_processors(processors)?;
            }
            process
                .settings
                .remember(class, processors.to_le_bytes().to_vec());
            DONE
        }
        PRIORITY_CLASS_EXTENDED => {
            const HAS_CLASS: u8 = 2;
            let [flags, _, priority, is_foreground] = from.cast::<[u8; 4]>().read()?;
            if flags & HAS_CLASS != 0 {
                set_priority_class(&process, vec![is_foreground, priority]);
            }
            DONE
        }
        PRIORITY_CLASS => {
            set_priority_class(&process, from.read_all(len as usize)?);
            DONE
        }
        class if REMEMBERED.contains(&class) => {
            process
                .settings
                .remember(class, from.read_all(len as usize)?);
            DONE
        }
        class if hint::ALL.contains(&class) => DONE,
        INSTRUMENTATION_CALLBACK => instrument(&process, from, len),
        SCHEDULER_SHARED_DATA => Err(NtStatus::NOT_SUPPORTED),
        class => {
            tracing::warn!(class, "unknown process setting");
            Err(NtStatus::INVALID_INFO_CLASS)
        }
    }
}

pub(super) fn return_from_callback(
    answer: User<u8>,
    len: u32,
    NtStatusArgument(status): NtStatusArgument,
) -> Reply {
    let mut bytes = vec![0; len as usize];
    if let Some(answer) = answer.given() {
        copy_in(answer.address(), &mut bytes)?;
    }
    Err(crate::cpu::return_from_callback(bytes, status))
}

pub(super) fn resume_context(context: User<Context>, Flag(tests_alert): Flag) -> Reply {
    resume_with(context, tests_alert.then_some(Delivery::ALL))
}

pub(super) fn resume_context_extended(context: User<Context>, options: u64) -> Reply {
    const BYTE: u64 = 0xff;
    const TESTS_ALERT: u32 = 1;
    const DELIVERS: u32 = 2;
    let delivery = if options <= BYTE {
        (options != 0).then_some(Delivery::ALL)
    } else {
        let [_, flags] = User::<[u32; 2]>::new(options).read()?;
        (flags & (TESTS_ALERT | DELIVERS) != 0).then_some(Delivery {
            tests_alert: flags & TESTS_ALERT != 0,
        })
    };
    resume_with(context, delivery)
}

fn resume_with(at: User<Context>, delivery: Option<Delivery>) -> Reply {
    let mut context = at.read()?;
    let vectors = Vectors::behind(at, context.flags)?;
    if context.flags & context_flags::DEBUG_REGISTERS == context_flags::DEBUG_REGISTERS {
        Process::current()
            .threads
            .current()?
            .set_debug(context.debug);
    }
    if let Some(delivery) = delivery
        && delivery.push_next(&mut context, vectors.as_ref())
    {
        unsafe { resume(&context, None) }
    }
    unsafe { resume(&context, vectors.as_ref()) }
}

pub(super) fn raise_exception(
    record: User<ExceptionRecord>,
    context: User<Context>,
    Flag(is_first_chance): Flag,
) -> Reply {
    let record = record.read()?;
    let at = context;
    let mut context = at.read()?;
    let vectors = Vectors::behind(at, context.flags)?;
    crate::cpu::trace_exception(&record, &context);
    if is_first_chance {
        return Err(dispatch_exception(&record, context, vectors.as_ref()));
    }
    if debugging::tell_exception(&record, &mut context, false) {
        unsafe { resume(&context, vectors.as_ref()) }
    }
    tracing::error!(
        code = %NtStatus(record.code),
        address = format_args!("{:#x}", record.address),
        "unhandled exception"
    );
    Process::current().exit(NtStatus(record.code))
}

pub(super) fn terminate(process: Handle, status: NtStatusArgument) -> Reply {
    if process.is_null() {
        Process::current().threads.end_others(status.0);
        return DONE;
    }
    let process = process_for(process, right::PROCESS_TERMINATE)?;
    if process.is_current() {
        drop(process);
        Process::current().exit(status.0);
    }
    process.terminate(status.0);
    DONE
}

fn telemetry(process: &Process) -> Fields {
    const HEADER_LEN: u32 = 0x60;
    let session = Session::current();
    let sid = process
        .token()
        .expect::<Token>()
        .map(|token| token.user().to_bytes())
        .unwrap_or_default();
    let path = session.device_path(process.program.path());
    let line = Beginning::of(process).and_then(|beginning| beginning.command_line());
    let line = line.unwrap_or_default();
    let texts = [path.as_str(), "", "", line.as_str()]
        .map(|text| crate::text::to_utf16_bytes(&format!("{text}\0")));
    let headers = process.program.headers();
    let mut fields = Fields::default()
        .half(HEADER_LEN)
        .half(process.id())
        .word(process.id().into())
        .word(process.created as u64)
        .word(0)
        .word(0)
        .word(process.id().into())
        .word(0)
        .half(process.session())
        .half(1)
        .half(headers.checksum)
        .half(headers.timestamp)
        .half(HEADER_LEN);
    let mut at = HEADER_LEN + sid.len() as u32;
    for text in &texts {
        fields = fields.half(at);
        at += text.len() as u32;
    }
    let fields = fields.until(HEADER_LEN as usize).bytes(&sid);
    texts.iter().fold(fields, |fields, text| fields.bytes(text))
}

fn read_from<const LEN: usize>(process: &Process, at: u64) -> Result<[u8; LEN], NtStatus> {
    let mut bytes = [0; LEN];
    super::memory::copy_from(process, at, &mut bytes)?;
    Ok(bytes)
}

struct Beginning<'a> {
    process: &'a Process,
    parameters: u64,
}

impl<'a> Beginning<'a> {
    fn of(process: &'a Process) -> Result<Self, NtStatus> {
        let at = process.peb + peb::PROCESS_PARAMETERS as u64;
        let parameters = u64::from_le_bytes(read_from(process, at)?);
        Ok(Self {
            process,
            parameters,
        })
    }

    fn text(&self, field: usize) -> Result<Vec<u8>, NtStatus> {
        let at = self.parameters + field as u64;
        let len = u16::from_le_bytes(read_from(self.process, at)?);
        let place = u64::from_le_bytes(read_from(self.process, at + 8)?);
        let mut text = vec![0; len.into()];
        super::memory::copy_from(self.process, place, &mut text)?;
        Ok(text)
    }

    fn command_line(&self) -> Result<String, NtStatus> {
        crate::text::from_utf16_bytes(&self.text(parameters::COMMAND_LINE)?)
    }

    fn window(&self) -> Result<Fields, NtStatus> {
        let flags_at = self.parameters + parameters::WINDOW_FLAGS as u64;
        let flags = read_from(self.process, flags_at)?;
        let title = self.text(parameters::WINDOW_TITLE)?;
        Ok(Fields::default()
            .half(u32::from_le_bytes(flags))
            .short(title.len() as u16)
            .bytes(&title))
    }
}

pub(super) fn open(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    client: User<ClientId>,
) -> Reply {
    let name = Name::read(attributes)?;
    let client = client.read()?;
    let process = Session::current()
        .process_or_rest(client.process as u32)
        .or_else(|| drivers::system_process(client.process))
        .ok_or(NtStatus::INVALID_CID)?;
    let object = Arc::new(Object::Process(process.clone()));
    let access = allowed(&object, access)?;
    let access = drivers::handle_opened(Subject::Process(&process), access);
    let handles = &Process::current().handles;
    handle.write(handles.insert(object, access, name.is_inherited()))?;
    DONE
}

mod attribute {
    pub(super) const NUMBER: u64 = 0xffff;
    pub(super) const PARENT: u64 = 0;
    pub(super) const DEBUGGER: u64 = 1;
    pub(super) const TOKEN: u64 = 2;
    pub(super) const CLIENT_ID: u64 = 3;
    pub(super) const IMAGE_NAME: u64 = 5;
    pub(super) const IMAGE_INFORMATION: u64 = 6;
    pub(super) const STANDARD_HANDLES: u64 = 10;
    pub(super) const HANDLES: u64 = 11;
    pub(super) const PROTECTION: u64 = 17;
    pub(super) const JOBS: u64 = 19;
}

#[derive(Default)]
struct Attributes {
    parent: Option<Handle>,
    debugger: Option<Handle>,
    token: Option<Handle>,
    client: Option<User<ClientId>>,
    image: Option<String>,
    information: Option<User<u8>>,
    copies_streams: bool,
    handles: Option<Vec<Handle>>,
    protection: Option<Protection>,
    jobs: Vec<Handle>,
}

impl Attributes {
    fn read(list: User<u64>) -> Result<Self, NtStatus> {
        let mut found = Self::default();
        let Some(list) = list.given() else {
            return Ok(found);
        };
        let len = list.read()?;
        for at in (8..len).step_by(32) {
            let [kind, size, value, _] = User::<[u64; 4]>::new(list.address() + at).read()?;
            match kind & attribute::NUMBER {
                attribute::PARENT => found.parent = Some(Handle(value)),
                attribute::DEBUGGER => found.debugger = Some(Handle(value)),
                attribute::TOKEN => found.token = Some(Handle(value)),
                attribute::CLIENT_ID => found.client = Some(User::new(value)),
                attribute::IMAGE_NAME => {
                    let mut text = vec![0; size as usize];
                    copy_in(value, &mut text)?;
                    found.image = Some(crate::text::from_utf16_bytes(&text)?);
                }
                attribute::IMAGE_INFORMATION => found.information = Some(User::new(value)),
                attribute::STANDARD_HANDLES => {
                    const STATE: u32 = 3;
                    found.copies_streams = User::<u32>::new(value).read()? & STATE != 0;
                }
                attribute::HANDLES => {
                    let handles = User::<u64>::new(value).read_all(size as usize / 8)?;
                    found.handles = Some(handles.into_iter().map(Handle).collect());
                }
                attribute::PROTECTION if value as u8 != 0 => {
                    let protection = Protection::from_byte(value as u8);
                    found.protection = Some(protection.ok_or(NtStatus::INVALID_PARAMETER)?);
                }
                attribute::PROTECTION => {}
                attribute::JOBS => {
                    let jobs = User::<u64>::new(value).read_all(size as usize / 8)?;
                    found.jobs = jobs.into_iter().map(Handle).collect();
                }
                other => tracing::debug!(other, "unknown process attribute"),
            }
        }
        Ok(found)
    }
}

pub(crate) fn start_process(mut birth: Birth) -> Result<Born, NtStatus> {
    let arrival = Arc::new(Arrival::default());
    birth.answer = Some(arrival.clone());
    on_server(move |server| {
        server
            .split(&[], || begin(birth))
            .map_err(|_| NtStatus::NO_MEMORY)
    })
    .map_err(|_| NtStatus::UNSUCCESSFUL)??;
    arrival.wait()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create(
    process_handle: User<Handle>,
    thread_handle: User<Handle>,
    process_access: u32,
    thread_access: u32,
    process_attributes: User<ObjectAttributes>,
    thread_attributes: User<ObjectAttributes>,
    process_flags: u32,
    thread_flags: u32,
    parameters: User<u8>,
    information: User<u8>,
    list: User<u64>,
) -> Reply {
    const BREAKS_AWAY: u32 = 1;
    const DEBUGS_NO_CHILDREN: u32 = 2;
    const INHERITS_HANDLES: u32 = 4;
    const IS_SUSPENDED: u32 = 1;
    let wanted = Attributes::read(list)?;
    let names = [
        Name::read(process_attributes)?,
        Name::read(thread_attributes)?,
    ];
    let creator = Process::current();
    let path = wanted.image.ok_or(NtStatus::INVALID_PARAMETER)?;
    let path = image_path(&path)?;
    let report = Report(information);
    let program = match program_at(&path, report) {
        Ok(program) => program,
        Err(refusal) => return Err(report.refuse(refusal)),
    };
    if Parts::does_without(program.path()) {
        return Err(NtStatus::OBJECT_NAME_NOT_FOUND);
    }
    if let Some(protection) = wanted.protection {
        expect_program(program.path(), protection)?;
    }
    let parent = match wanted.parent {
        Some(parent) => process_for(parent, right::PROCESS_CREATE_PROCESS)?,
        None => Process::current_shared(),
    };
    let handles = if process_flags & INHERITS_HANDLES != 0 {
        parent.handles.inherited(wanted.handles.as_deref())
    } else {
        HandleTable::default()
    };
    let parameters = Parameters::read(parameters)?;
    tracing::debug!(line = parameters.command_line(), "starting program");
    crate::demand::note_program(&parameters.command_line());
    if wanted.copies_streams || process_flags & INHERITS_HANDLES == 0 {
        for stream in parameters.streams() {
            let _ = handles.adopt(stream, &creator.handles);
        }
    }
    if program.headers().subsystem == rikka_nt_image::Subsystem::WindowsConsole
        && let Some(console) = parameters.console()
    {
        let _ = handles.adopt(console, &creator.handles);
    }
    let token = match wanted.token {
        Some(token) => primary_token(token)?
            .expect::<Token>()?
            .duplicate(TokenKind::Primary),
        None => parent.token().expect::<Token>()?.inherited(),
    };
    let token = token.trusted(wanted.protection.map(Protection::trust).unwrap_or_default());
    let mut jobs = parent.jobs();
    jobs.retain(|job| job.takes_child(process_flags & BREAKS_AWAY != 0));
    for job in &wanted.jobs {
        jobs.push(job_of(*job)?);
    }
    let debugger = match wanted.debugger {
        Some(debugger) => Some(debugger_of(debugger)?),
        None => parent.debugged.inherited(),
    };
    let debugged = Debugged::by(debugger);
    debugged.set_inherited(process_flags & DEBUGS_NO_CHILDREN == 0);
    let is_suspended = thread_flags & IS_SUSPENDED != 0;
    let tells_drivers = drivers::wants_processes();
    let command_line = if tells_drivers {
        parameters.command_line().to_owned()
    } else {
        String::new()
    };
    let born = start_process(Birth {
        program: program.clone(),
        parameters,
        handles,
        parent: parent.id(),
        origin: Some(creator.origin),
        protection: wanted.protection,
        token: Arc::new(Object::Token(token)),
        jobs,
        debugged,
        terminal: None,
        is_suspended: is_suspended || tells_drivers,
        is_servant: false,
        routine: None,
        answer: None,
    })?;
    if tells_drivers {
        if let Err(status) = drivers::process_begins(&born.process, &command_line) {
            born.process.terminate(status);
            return Err(status);
        }
        drivers::thread_begins(born.process.id(), born.thread.id());
        if !is_suspended {
            born.thread.resume();
        }
    }
    tracing::debug!(id = born.process.host_id(), "program started");
    let process = Arc::new(Object::Process(born.process.clone()));
    let thread = Arc::new(Object::Thread(born.thread.clone()));
    let accesses = allowed(&process, process_access)
        .and_then(|own| Ok([own, allowed(&thread, thread_access)?]))
        .inspect_err(|status| born.process.terminate(*status))?;
    report.succeed(&born, &program)?;
    if let Some(client) = wanted.client {
        client.write(born.thread.client)?;
    }
    if let Some(information) = wanted.information {
        let bytes = image_information(&program);
        bytes.reply(information, u32::MAX, User::new(0))?;
    }
    let places = [process_handle, thread_handle];
    let born = [process, thread].into_iter().zip(accesses);
    for (((object, access), name), place) in born.zip(names).zip(places) {
        let handles = &creator.handles;
        place.write(handles.insert(object, access, name.is_inherited()))?;
    }
    DONE
}

pub(crate) fn image_path(name: &str) -> Result<PathBuf, NtStatus> {
    match locate(&Name::absolute(name))? {
        Location::Disk { path, .. } => Ok(path),
        _ => Err(NtStatus::OBJECT_PATH_SYNTAX_BAD),
    }
}

#[derive(Debug)]
pub(super) struct NtStatusArgument(pub(super) NtStatus);

impl super::arguments::Argument for NtStatusArgument {
    fn from_raw(raw: u64) -> Self {
        Self(NtStatus(raw as u32))
    }
}

pub(super) fn next(
    after: Handle,
    access: u32,
    attributes: u32,
    _flags: u32,
    handle: User<Handle>,
) -> Reply {
    let last = if after.is_null() {
        0
    } else {
        process_of(after)?.id()
    };
    let processes = Session::current().processes();
    let next = processes.into_iter().find(|process| process.id() > last);
    let object = Object::Process(next.ok_or(NtStatus::NO_MORE_ENTRIES)?);
    hand_out(object, access, attributes, handle)
}

pub(super) fn next_thread(
    process: Handle,
    after: Handle,
    access: u32,
    attributes: u32,
    _flags: u32,
    handle: User<Handle>,
) -> Reply {
    let last = if after.is_null() {
        0
    } else {
        thread_of(after)?.id()
    };
    let mut threads = process_of(process)?.threads.all();
    threads.sort_by_key(|thread| thread.id());
    let next = threads.into_iter().find(|thread| thread.id() > last);
    let object = Object::Thread(next.ok_or(NtStatus::NO_MORE_ENTRIES)?);
    hand_out(object, access, attributes, handle)
}

fn hand_out(object: Object, access: u32, attributes: u32, to: User<Handle>) -> Reply {
    const IS_INHERITED: u32 = 2;
    let handles = &Process::current().handles;
    let is_inherited = attributes & IS_INHERITED != 0;
    let access = allowed(&object, access)?;
    to.write(handles.insert(Arc::new(object), access, is_inherited))?;
    DONE
}

pub(super) fn suspend(process: Handle) -> Reply {
    process_for(process, right::PROCESS_SUSPEND_RESUME)?.suspend();
    DONE
}

pub(super) fn resume_all(process: Handle) -> Reply {
    process_for(process, right::PROCESS_SUSPEND_RESUME)?.resume();
    DONE
}

pub(super) fn create_holding(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    process: Handle,
    _reserved: u32,
) -> Reply {
    let held = Held::Process(process_of(process)?);
    super::sync::create(handle, access, attributes, |_| {
        Ok(Object::Holding(Holding::new(held)))
    })
}

pub(super) fn change_state(holding: Handle, process: Handle, change: u32) -> Reply {
    change_holding(holding, &Held::Process(process_of(process)?), change)
}

pub(super) fn change_holding(holding: Handle, held: &Held, change: u32) -> Reply {
    const SUSPENDS: u32 = 0;
    const RESUMES: u32 = 1;
    let holding = Process::current().handles.get(holding)?;
    let suspends = match change {
        SUSPENDS => true,
        RESUMES => false,
        _ => return Err(NtStatus::INVALID_PARAMETER),
    };
    holding.expect::<Holding>()?.change(held, suspends)?;
    DONE
}
