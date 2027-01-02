use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use rikka_nt_abi::NtStatus;
use rikka_nt_shared::{Private, RwLock};

use super::callback::{enter_callback, return_from_callback};
use super::entry::{Entry, Frame, SERVICE_COUNT, current_frame, register};
use super::host::{self, HostFunction};
use super::{User, compat};
use crate::memory::{Placement, Protect};
use crate::process::{KernelRoutine, Process};
use crate::services::arguments::Service as _;
use crate::shared_data::ENTRY_POINTER;

const FIRST: u32 = 0x1800;
pub(super) const RETURN: u32 = FIRST;
const STUB_LEN: usize = 48;
const PADDING: u8 = 0xcc;
const REGISTER_ARGUMENTS: usize = 4;
const RETURN_ADDRESS_LEN: u64 = 8;

static NEXT: AtomicU32 = AtomicU32::new(FIRST + 1);

const TRACE_TARGET: &str = "rikka_nt::driver";

/// A function a driver hands out.
#[derive(Clone, Copy, Debug)]
pub struct DriverFunction {
    pub name: &'static str,
    pub answer: Answer,
    /// Which of the first four arguments are floating point numbers, whose
    /// bits then arrive as integers.
    pub floats: &'static [usize],
}

/// Who answers a function of a driver.
#[derive(Clone, Copy, Debug)]
pub enum Answer {
    Kernel(Entry),
    /// A function of the host with the same arguments.
    Host(HostFunction),
    /// Nobody: calls are logged and answered with zero. Programs of 32 bits
    /// leave it to the function to take so many arguments away.
    Missing(usize),
}

impl Answer {
    /// What answers a function that is implemented by `entry`, if at all.
    #[doc(hidden)]
    #[must_use]
    pub const fn kernel_or_missing(entry: Option<Entry>, count: usize) -> Self {
        match entry {
            Some(entry) => Self::Kernel(entry),
            None => Self::Missing(count),
        }
    }
}

static NAMED: [RwLock<Option<DriverFunction>>; SERVICE_COUNT] =
    [const { RwLock::new(None) }; SERVICE_COUNT];

fn named(frame: &Frame) -> Option<DriverFunction> {
    *NAMED[frame.number as usize].read()
}

unsafe extern "sysv64" fn missing(frame: &mut Frame) -> u64 {
    if let Some(DriverFunction {
        name,
        answer: Answer::Missing(count),
        ..
    }) = named(frame)
    {
        tracing::warn!(name, "driver function is not implemented");
        frame.drop_arguments(count);
    }
    0
}

unsafe extern "sysv64" fn first_of_host(frame: &mut Frame) -> u64 {
    let Some(DriverFunction {
        name,
        answer: Answer::Host(function),
        ..
    }) = named(frame)
    else {
        return 0;
    };
    let answer = function.answer(frame, name);
    if function.is_forwarded() && !frame.is_compat() {
        register(frame.number as u32, host::forward_found);
    }
    answer
}

unsafe extern "sysv64" fn traced(frame: &mut Frame) -> u64 {
    let Some(DriverFunction { name, answer, .. }) = named(frame) else {
        return 0;
    };
    tracing::trace!(target: TRACE_TARGET, "{name}");
    let answer = match answer {
        Answer::Kernel(entry) => unsafe { entry.0(frame) },
        Answer::Host(function) => function.answer(frame, name),
        Answer::Missing(_) => 0,
    };
    tracing::trace!(target: TRACE_TARGET, "{name} = {answer:#x}");
    answer
}

fn stub(number: u32, floats: &[usize]) -> [u8; STUB_LEN] {
    let mut code = Vec::with_capacity(STUB_LEN);
    for float in floats {
        let to_integer: &[u8] = match float {
            0 => &[0x66, 0x48, 0x0f, 0x7e, 0xc1],
            1 => &[0x66, 0x48, 0x0f, 0x7e, 0xca],
            2 => &[0x66, 0x49, 0x0f, 0x7e, 0xd0],
            3 => &[0x66, 0x49, 0x0f, 0x7e, 0xd9],
            _ => &[],
        };
        code.extend(to_integer);
    }
    code.extend([0x49, 0x89, 0xca, 0xb8]);
    code.extend(number.to_le_bytes());
    code.extend([0xff, 0x24, 0x25]);
    code.extend(ENTRY_POINTER.to_le_bytes());
    let mut stub = [PADDING; STUB_LEN];
    stub[..code.len()].copy_from_slice(&code);
    stub
}

pub(crate) fn driver_stub(number: u32, floats: &[usize], is_compat: bool) -> Vec<u8> {
    if is_compat {
        compat::stub(number).to_vec()
    } else {
        stub(number, floats).to_vec()
    }
}

pub(crate) fn number_functions(functions: &[DriverFunction]) -> Result<u32, NtStatus> {
    let count = functions.len() as u32;
    let first = NEXT.fetch_add(count, Ordering::Relaxed);
    if (first + count) as usize > SERVICE_COUNT {
        return Err(NtStatus::NO_MEMORY);
    }
    let is_traced = tracing::enabled!(target: TRACE_TARGET, tracing::Level::TRACE);
    for (number, function) in (first..).zip(functions) {
        *NAMED[number as usize].write() = Some(*function);
        register(
            number,
            match function.answer {
                Answer::Missing(_) => missing,
                _ if is_traced => traced,
                Answer::Kernel(entry) => entry.0,
                Answer::Host(_) => first_of_host,
            },
        );
    }
    Ok(first)
}

pub(super) fn write_code(code: &[u8]) -> Result<u64, NtStatus> {
    let memory = &Process::current().memory;
    let range = memory.allocate(code.len(), Placement::ANYWHERE, Protect::EXECUTE_READ_WRITE)?;
    User::new(range.start as u64).write_all(code)?;
    Ok(range.start as u64)
}

/// Makes functions user mode can call and returns their addresses.
pub fn driver_functions(functions: &[DriverFunction]) -> Result<Vec<u64>, NtStatus> {
    if functions.is_empty() {
        return Ok(Vec::new());
    }
    let is_compat = Process::current().narrow.is_some();
    let first = number_functions(functions)?;
    let mut code = Vec::with_capacity(functions.len() * STUB_LEN);
    for (number, function) in (first..).zip(functions) {
        code.extend(driver_stub(number, function.floats, is_compat));
        code.resize(code.len().next_multiple_of(STUB_LEN), PADDING);
    }
    let base = write_code(&code)?;
    Ok((0..functions.len())
        .map(|index| base + (index * STUB_LEN) as u64)
        .collect())
}

pub(crate) fn kernel_routine(routine: KernelRoutine) -> Result<u64, NtStatus> {
    static ROUTINE: OnceLock<KernelRoutine> = OnceLock::new();
    let run = || -> u64 {
        let status = ROUTINE.get().map_or(0, |routine| routine());
        Process::current().exit(NtStatus(status));
    };
    ROUTINE
        .set(routine)
        .map_err(|_| NtStatus::INVALID_PARAMETER)?;
    let functions = [DriverFunction {
        name: "kernel routine",
        answer: Answer::Kernel(run.entry()),
        floats: &[],
    }];
    driver_functions(&functions).map(|addresses| addresses[0])
}

fn returned(value: u64) -> u32 {
    return_from_callback(value.to_le_bytes().to_vec(), NtStatus::SUCCESS).0
}

fn trampoline() -> Result<u64, NtStatus> {
    static TRAMPOLINE: OnceLock<Result<u64, NtStatus>> = OnceLock::new();
    *TRAMPOLINE.get_or_init(|| {
        const POP_AND_CALL: [u8; 12] = [
            0x58, 0x59, 0x5a, 0x41, 0x58, 0x41, 0x59, 0xff, 0xd0, 0x48, 0x89, 0xc1,
        ];
        let mut code = POP_AND_CALL.to_vec();
        code.extend(stub(RETURN, &[]));
        write_code(&code)
    })
}

/// Calls a function of user mode and returns what it answers.
///
/// User mode may call the kernel again before this returns, so no lock may be
/// held.
pub fn call_function(function: u64, arguments: &[u64]) -> Result<u64, NtStatus> {
    let _shared = Private::leave();
    let frame = current_frame().ok_or(NtStatus::UNSUCCESSFUL)?;
    register(RETURN, returned.entry().0);
    if frame.is_compat() {
        let status = compat::call(frame, function as u32, arguments)?;
        return answered(status);
    }
    let trampoline = trampoline()?;
    let slots = arguments.len().max(REGISTER_ARGUMENTS) + REGISTER_ARGUMENTS + 1;
    let above = frame.rsp - RETURN_ADDRESS_LEN;
    let at_call = (above - 8 * (slots - REGISTER_ARGUMENTS - 1) as u64) & !0xf;
    let stack = at_call - 8 * (REGISTER_ARGUMENTS + 1) as u64;
    let mut words = vec![0; REGISTER_ARGUMENTS + 1];
    words[0] = function;
    let (registers, rest) = arguments.split_at(arguments.len().min(REGISTER_ARGUMENTS));
    words[1..=registers.len()].copy_from_slice(registers);
    if !rest.is_empty() {
        words.extend([0; REGISTER_ARGUMENTS]);
        words.extend(rest);
    }
    User::new(stack).write_all(&words)?;
    answered(NtStatus(unsafe {
        enter_callback(stack, trampoline, trampoline)
    }))
}

fn answered(status: NtStatus) -> Result<u64, NtStatus> {
    let answer = super::callback::take_answer();
    if !status.is_success() {
        return Err(status);
    }
    Ok(answer
        .first_chunk()
        .map_or(0, |bytes| u64::from_le_bytes(*bytes)))
}
