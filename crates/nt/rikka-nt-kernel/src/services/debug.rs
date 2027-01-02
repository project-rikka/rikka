use std::sync::Arc;

use rikka_nt_abi::{ClientId, Handle, NtStatus, ObjectAttributes};

use super::arguments::{DONE, Flag, Reply};
use super::birth::hand_out_image;
use super::fields::Fields;
use super::object::{process_for, process_of};
use super::process::NtStatusArgument;
use super::sync::{deadline, wait_for};
use crate::access::right;
use crate::cpu::User;
use crate::debugging::{self, Debugger, Module, News, Report};
use crate::objects::Object;
use crate::process::Process;

const KILLS_ON_CLOSE: u32 = 1;

pub(super) fn create(
    handle: User<Handle>,
    access: u32,
    attributes: User<ObjectAttributes>,
    flags: u32,
) -> Reply {
    if flags & !KILLS_ON_CLOSE != 0 {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    super::sync::create(handle, access, attributes, |_| {
        let debugger = Debugger::new(flags & KILLS_ON_CLOSE != 0);
        Ok(Object::Debugger(Arc::new(debugger)))
    })
}

pub(super) fn debugger_of(handle: Handle) -> Result<Arc<Debugger>, NtStatus> {
    match &*Process::current().handles.get(handle)? {
        Object::Debugger(debugger) => Ok(debugger.clone()),
        _ => Err(NtStatus::OBJECT_TYPE_MISMATCH),
    }
}

pub(super) fn set(
    debugger: Handle,
    class: u32,
    from: User<u32>,
    len: u32,
    returned: User<u32>,
) -> Reply {
    const FLAGS: u32 = 1;
    if class != FLAGS {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    if let Some(returned) = returned.given() {
        returned.write(size_of::<u32>() as u32)?;
    }
    if len as usize != size_of::<u32>() {
        return Err(NtStatus::INFO_LENGTH_MISMATCH);
    }
    let flags = from.read()?;
    if flags & !KILLS_ON_CLOSE != 0 {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    debugger_of(debugger)?.set_kills_on_close(flags & KILLS_ON_CLOSE != 0);
    DONE
}

pub(super) fn attach(process: Handle, debugger: Handle) -> Reply {
    let process = process_for(process, right::PROCESS_SUSPEND_RESUME)?;
    let is_narrow = |process: &Process| process.narrow.is_some();
    if is_narrow(Process::current()) && !is_narrow(&process) {
        return Err(NtStatus::NOT_SUPPORTED);
    }
    debugging::attach(&process, &debugger_of(debugger)?)?;
    DONE
}

pub(super) fn detach(process: Handle, debugger: Handle) -> Reply {
    debugging::detach(&process_of(process)?, &debugger_of(debugger)?)?;
    DONE
}

pub(super) fn proceed(
    debugger: Handle,
    client: User<ClientId>,
    NtStatusArgument(status): NtStatusArgument,
) -> Reply {
    const EXCEPTION_HANDLED: u32 = 0x0001_0001;
    const CONTINUE: u32 = 0x0001_0002;
    const REPLY_LATER: u32 = NtStatus::DBG_REPLY_LATER.0;
    const TERMINATE_THREAD: u32 = 0x4001_0003;
    const TERMINATE_PROCESS: u32 = 0x4001_0004;
    const EXCEPTION_NOT_HANDLED: u32 = 0x8001_0001;
    if !matches!(
        status.0,
        EXCEPTION_HANDLED
            | CONTINUE
            | REPLY_LATER
            | TERMINATE_THREAD
            | TERMINATE_PROCESS
            | EXCEPTION_NOT_HANDLED
    ) {
        return Err(NtStatus::INVALID_PARAMETER);
    }
    debugger_of(debugger)?.answer(client.read()?, status)?;
    DONE
}

pub(super) fn wait(
    debugger: Handle,
    Flag(is_alertable): Flag,
    timeout: User<i64>,
    to: User<u8>,
) -> Reply {
    const LEN: usize = 0xb8;
    let deadline = deadline(timeout)?;
    let debugger = debugger_of(debugger)?;
    loop {
        if let Some(report) = debugger.read()? {
            let fields = describe(&report)?.until(LEN);
            to.write_all(&fields.into_bytes())?;
            return DONE;
        }
        let waited = wait_for(&[debugger.waitable()], false, deadline, is_alertable)?;
        if waited != NtStatus::SUCCESS {
            return Ok(waited);
        }
    }
}

fn hand_out(object: Object) -> u64 {
    const ALL_ACCESS: u32 = 0x1f_ffff;
    let handles = &Process::current().handles;
    handles.insert(Arc::new(object), ALL_ACCESS, false).0
}

fn hand_out_file(module: &Module) -> u64 {
    hand_out_image(&module.path).map_or(0, |handle| handle.0)
}

fn describe(report: &Report) -> Result<Fields, NtStatus> {
    mod state {
        pub(super) const THREAD_STARTED: u32 = 2;
        pub(super) const PROCESS_STARTED: u32 = 3;
        pub(super) const THREAD_ENDED: u32 = 4;
        pub(super) const PROCESS_ENDED: u32 = 5;
        pub(super) const EXCEPTION: u32 = 6;
        pub(super) const BREAKPOINT: u32 = 7;
        pub(super) const SINGLE_STEP: u32 = 8;
        pub(super) const LOADED: u32 = 9;
        pub(super) const UNLOADED: u32 = 10;
    }
    let as_state = |state: u32| {
        Fields::default()
            .half(state)
            .word(report.client.process)
            .word(report.client.thread)
    };
    Ok(match &report.news {
        News::Exception {
            record,
            is_first_chance,
        } => {
            let state = match NtStatus(record.code) {
                NtStatus::BREAKPOINT => state::BREAKPOINT,
                NtStatus::SINGLE_STEP => state::SINGLE_STEP,
                _ => state::EXCEPTION,
            };
            let fields = as_state(state)
                .half(record.code)
                .half(record.flags)
                .word(record.next)
                .word(record.address)
                .half(record.parameter_count)
                .half(0);
            let fields = record.parameters.into_iter().fold(fields, Fields::word);
            fields.half((*is_first_chance).into())
        }
        News::ThreadStarted(thread) => as_state(state::THREAD_STARTED)
            .word(hand_out(Object::Thread(thread.clone())))
            .half(0)
            .word(thread.start_address()),
        News::ProcessStarted {
            process,
            thread,
            program,
        } => as_state(state::PROCESS_STARTED)
            .word(hand_out(Object::Process(process.clone())))
            .word(hand_out(Object::Thread(thread.clone())))
            .word(0)
            .word(hand_out_file(program))
            .word(program.base)
            .half(program.symbols[0])
            .half(program.symbols[1])
            .word(0)
            .word(thread.start_address()),
        News::ThreadEnded(status) => as_state(state::THREAD_ENDED).half(*status),
        News::ProcessEnded(status) => as_state(state::PROCESS_ENDED).half(*status),
        News::Loaded(module) => as_state(state::LOADED)
            .word(hand_out_file(module))
            .word(module.base)
            .half(module.symbols[0])
            .half(module.symbols[1])
            .word(module.name),
        News::Unloaded(base) => as_state(state::UNLOADED).word(*base),
    })
}
