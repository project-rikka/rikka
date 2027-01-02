use std::sync::atomic::Ordering;

use rikka_nt_abi::{Handle, NtStatus};
use rikka_nt_kernel::subsystem::{
    Deadline, ObjectRef, User, current_thread_id, monotonic_nanoseconds, set_last_error,
};

use super::{session, window};
use crate::default;
use crate::hooks::{self, Data};
use crate::keyboard::VK_PACKET;
use crate::messages::{
    self, Filter, Input, Manner, Message, Refusal, Routine, WM_CHAR, WM_KEYDOWN, WM_KEYUP,
    WM_MOUSEMOVE, WM_QUIT, WM_SYSCHAR, WM_SYSKEYDOWN, WM_SYSKEYUP, call_window, kinds,
    send_from_program,
};
use crate::mouse::HIT_CLIENT;
use crate::session::Session;
use crate::text_services;
use crate::threads;

const KIND_DEFAULT: u32 = 0x29e;
const KIND_MENU: u32 = 0x29c;
const KIND_DESKTOP: u32 = 0x29d;
const KIND_BEFORE_WINDOW: u32 = 0x2ab;
const KIND_AFTER_WINDOW: u32 = 0x2ac;
const KIND_SEND: u32 = 0x2b1;
const KIND_SEND_FAST: u32 = 0x2b2;
const KIND_SEND_TIMEOUT: u32 = 0x2b3;
const KIND_PROCEDURE: u32 = 0x2b4;
const KIND_BROADCAST: u32 = 0x2b5;
const KIND_NOTIFY: u32 = 0x2b7;
const KIND_CALLBACK: u32 = 0x2b8;

const BROADCAST: u64 = 0xffff;
const TOPMOST_BROADCAST: u64 = 0xffff_ffff;
const PAGE_OF_MESSAGES: u32 = u32::MAX;
const STATUS_USER_APC: u32 = 0xc0;
const WAIT_FAILED: u32 = u32::MAX;
const WAIT_TIMEOUT: u32 = 0x102;

fn filter(window: u64, first: u32, last: u32, kinds: u32) -> Filter {
    const POSTED_TO_THREAD: u64 = u64::MAX;
    Filter {
        window: if window == POSTED_TO_THREAD {
            PAGE_OF_MESSAGES
        } else {
            window as u32
        },
        first,
        last,
        kinds,
    }
}

fn through_hooks(session: &Session, message: Message, removes: bool) -> Option<Message> {
    const ACTION: u32 = 0;
    const NOT_REMOVED: u32 = 3;
    let code = if removes { ACTION } else { NOT_REMOVED };
    let is_kept = match message.number {
        WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP => hooks::run(
            session,
            hooks::KEYBOARD,
            code,
            message.wide,
            &mut Data::Word(message.long),
        ),
        number @ (0x0200..=0x020e | 0x00a0..=0x00ad) if hooks::has(hooks::MOUSE) => {
            let hit = if number < WM_MOUSEMOVE {
                i32::from(message.wide as i16)
            } else {
                HIT_CLIENT
            };
            let mut mouse = [0; 0x28];
            mouse[..4].copy_from_slice(&message.point.x.to_le_bytes());
            mouse[4..8].copy_from_slice(&message.point.y.to_le_bytes());
            mouse[8..16].copy_from_slice(&message.window.to_le_bytes());
            mouse[16..20].copy_from_slice(&hit.to_le_bytes());
            mouse[32..36].copy_from_slice(&((message.wide >> 16) as u32).to_le_bytes());
            hooks::run(
                session,
                hooks::MOUSE,
                code,
                message.number.into(),
                &mut Data::Mouse(mouse),
            )
        }
        _ => None,
    };
    if is_kept.is_some_and(|answer| answer != 0) {
        return None;
    }
    let mut message = message;
    text_services::see(session, &mut message, removes);
    let mut data = Data::Message(message);
    hooks::run(
        session,
        hooks::GET_MESSAGE,
        ACTION,
        removes.into(),
        &mut data,
    );
    match data {
        Data::Message(message) => Some(message),
        _ => Some(message),
    }
}

fn hand_over(session: &Session, to: User<Message>, message: Message) -> Result<(), NtStatus> {
    let mut message = message;
    if message.point == crate::geometry::Point::default() {
        message.point = session.input.pointer();
    }
    if let Ok(thread) = threads::current(session) {
        *thread.last_point.lock() = message.point;
        thread.last_time.store(message.time, Ordering::Relaxed);
        thread.extra.store(0, Ordering::Relaxed);
        if message.wide == u64::from(VK_PACKET) && message.private != 0 {
            let unit = message.private as u16;
            thread.injected.store(unit, Ordering::Relaxed);
        }
    }
    to.write(message)
}

pub(super) fn next(to: User<Message>, window: u64, first: u32, last: u32) -> i32 {
    const FAILED: i32 = -1;
    let Some(session) = session() else {
        return FAILED;
    };
    let Ok(thread) = threads::current(session) else {
        return FAILED;
    };
    let message = loop {
        let Ok(message) = thread
            .queue
            .wait(session, &filter(window, first, last, kinds::ALL))
        else {
            return FAILED;
        };
        if let Some(message) = through_hooks(session, message, true) {
            break message;
        }
    };
    match hand_over(session, to, message) {
        Ok(()) => (message.number != WM_QUIT).into(),
        Err(_) => FAILED,
    }
}

pub(super) fn peek(
    to: User<Message>,
    window: u64,
    first: u32,
    last: u32,
    flags: u32,
    _is_processing: u32,
) -> bool {
    const REMOVES: u32 = 1;
    let Some(session) = session() else {
        return false;
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    let removes = flags & REMOVES != 0;
    let kinds = match flags >> 16 {
        0 => kinds::ALL,
        kinds => kinds,
    };
    let wanted = filter(window, first, last, kinds);
    while let Some(message) = thread.queue.poll(session, &wanted, removes) {
        if let Some(message) = through_hooks(session, message, removes) {
            return hand_over(session, to, message).is_ok();
        }
        if !removes {
            thread.queue.poll(session, &wanted, true);
        }
    }
    session.display.flush();
    false
}

pub(super) fn wait() -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    loop {
        thread.queue.dispatch_sent(session);
        if thread.queue.state(session, kinds::ALL, true).1 != 0 {
            return true;
        }
        if thread.queue.rest(session).is_err() {
            return false;
        }
    }
}

pub(super) fn wait_for_objects(
    count: u32,
    handles: User<Handle>,
    milliseconds: u32,
    kinds: u32,
    flags: u32,
) -> u32 {
    const FOREVER: u32 = u32::MAX;
    const FOR_ALL: u32 = 1;
    const IS_ALERTABLE: u32 = 2;
    const TAKES_OLD: u32 = 4;
    let Some(session) = session() else {
        return WAIT_FAILED;
    };
    let objects: Result<Vec<ObjectRef>, NtStatus> = (0..count as usize)
        .map(|index| ObjectRef::from_handle(handles.at(index).read()?))
        .collect();
    let (Ok(objects), Ok(thread)) = (objects, threads::current(session)) else {
        const ERROR_INVALID_HANDLE: u32 = 6;
        set_last_error(ERROR_INVALID_HANDLE);
        return WAIT_FAILED;
    };
    if flags & FOR_ALL != 0 {
        tracing::debug!("waiting for all objects and messages is taken as for any");
    }
    let end = (milliseconds != FOREVER)
        .then(|| monotonic_nanoseconds() + u64::from(milliseconds) * 1_000_000);
    loop {
        if thread.queue.has(session, kinds, flags & TAKES_OLD != 0) {
            return count;
        }
        let deadline = end.map_or(Deadline::Never, Deadline::Monotonic);
        let is_alertable = flags & IS_ALERTABLE != 0;
        match (thread.queue).rest_with(session, &objects, deadline, is_alertable) {
            Ok(Some(index)) => return index as u32,
            Ok(None) if end.is_some_and(|end| end <= monotonic_nanoseconds()) => {
                return WAIT_TIMEOUT;
            }
            Ok(None) => {}
            Err(status) if status.0 == STATUS_USER_APC => return STATUS_USER_APC,
            Err(_) => return WAIT_FAILED,
        }
    }
}

pub(super) fn has_input(session: &Session) -> bool {
    const INPUT: u32 = kinds::KEY | kinds::BUTTON;
    threads::current(session).is_ok_and(|thread| thread.queue.state(session, INPUT, false).0 != 0)
}

pub(super) fn set_text_services(state: u32) -> bool {
    let thread = session().and_then(|session| threads::current(session).ok());
    if let Some(thread) = &thread {
        thread.queue.record.set_text_services(state);
    }
    thread.is_some()
}

fn status_of_queue(kinds: u32, takes: bool) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    let Ok(thread) = threads::current(session) else {
        return 0;
    };
    let (waiting, news) = thread.queue.state(session, kinds, takes);
    waiting << 16 | news
}

pub(super) fn queue_status(kinds: u32) -> u32 {
    status_of_queue(kinds, true)
}

pub(super) fn queue_status_seen(kinds: u32) -> u32 {
    status_of_queue(kinds, false)
}

fn tell_of_completions(window: u64) -> Option<(Handle, u32)> {
    const ERROR_ALREADY_INITIALIZED: u32 = 1247;
    const ERROR_INVALID_PARAMETER: u32 = 87;
    const ERROR_NOT_ENOUGH_MEMORY: u32 = 8;
    let session = session()?;
    let window = self::window(session, window)?;
    let thread = threads::current(session).ok()?;
    let Ok(completions) = thread.queue.completions() else {
        set_last_error(ERROR_NOT_ENOUGH_MEMORY);
        return None;
    };
    match completions.add(window) {
        Ok(number) => Some((completions.handle(), number)),
        Err(refusal) => {
            set_last_error(match refusal {
                Refusal::IsTold => ERROR_INVALID_PARAMETER,
                Refusal::NoPlace => ERROR_ALREADY_INITIALIZED,
            });
            None
        }
    }
}

pub(super) fn completion_port(window: u64) -> u64 {
    tell_of_completions(window).map_or(0, |(handle, _)| handle.0)
}

pub(super) fn completion_port_for(window: u64, number: User<u32>) -> u64 {
    tell_of_completions(window)
        .and_then(|(handle, given)| number.write(given).ok().map(|()| handle.0))
        .unwrap_or(0)
}

pub(super) fn collect_completions(window: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(window) = self::window(session, window) else {
        return false;
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    let Ok(completions) = thread.queue.completions() else {
        return false;
    };
    let number = completions.number_of(window);
    if number.is_some() {
        completions.collect(&thread.queue, number);
    }
    number.is_some()
}

pub(super) fn call_in_turn(window: u64) -> u32 {
    const DONE: u32 = 2;
    let Some(session) = session() else {
        return 0;
    };
    let Some(window) = self::window(session, window) else {
        return 0;
    };
    let owner = session.windows.lock().get(window).map(|found| found.thread);
    match owner.and_then(|owner| session.threads.get(owner)) {
        Some(thread) => {
            thread.queue.post_input(Input::Turn { window });
            DONE
        }
        None => 0,
    }
}

pub(super) fn dispatch(message: User<Message>) -> u64 {
    let (Some(session), Ok(message)) = (session(), message.read()) else {
        return 0;
    };
    if message.window == 0 {
        return 0;
    }
    let Some(handle) = window(session, message.window) else {
        return 0;
    };
    call_window(session, handle, message.number, message.wide, message.long)
}

pub(super) fn translate(message: User<Message>, _flags: u32) -> bool {
    let (Some(session), Ok(message)) = (session(), message.read()) else {
        return false;
    };
    if !matches!(message.number, WM_KEYDOWN | WM_SYSKEYDOWN) {
        return matches!(message.number, 0x0101 | 0x0105);
    }
    let number = if message.number == WM_KEYDOWN {
        WM_CHAR
    } else {
        WM_SYSCHAR
    };
    let units = if message.wide == u64::from(VK_PACKET) {
        let thread = threads::current(session);
        let injected = thread.map_or(0, |thread| thread.injected.load(Ordering::Relaxed));
        vec![injected]
    } else {
        super::input::typed_units(session, message.wide as u8)
    };
    for unit in units {
        messages::post(
            session,
            message.window as u32,
            number,
            unit.into(),
            message.long,
        );
    }
    true
}

pub(super) fn post(handle: u64, number: u32, wide: u64, long: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    if matches!(handle, BROADCAST | TOPMOST_BROADCAST) {
        let tops = session.windows.lock().top_levels();
        for top in tops {
            messages::post(session, top, number, wide, long);
        }
        return true;
    }
    if handle == 0 {
        return messages::post(session, 0, number, wide, long);
    }
    window(session, handle)
        .is_some_and(|handle| messages::post(session, handle, number, wide, long))
}

pub(super) fn post_to_thread(thread: u32, number: u32, wide: u64, long: u64) -> bool {
    const ERROR_INVALID_THREAD_ID: u32 = 1444;
    let thread = session().and_then(|session| session.threads.get(thread));
    match thread {
        Some(thread) => {
            thread.queue.post(Message::new(0, number, wide, long));
            true
        }
        None => {
            set_last_error(ERROR_INVALID_THREAD_ID);
            false
        }
    }
}

pub(super) fn post_quit(code: i32) -> bool {
    session()
        .and_then(|session| threads::current(session).ok())
        .map(|thread| thread.queue.post_quit(code))
        .is_some()
}

fn send_to(
    session: &Session,
    handle: u64,
    message: &Message,
    is_ansi: bool,
    manner: Manner,
) -> Option<u64> {
    if matches!(handle, BROADCAST | TOPMOST_BROADCAST) {
        let tops = session.windows.lock().top_levels();
        for top in tops {
            send_from_program(session, top, message, is_ansi, manner);
        }
        return Some(1);
    }
    let handle = window(session, handle)?;
    send_from_program(session, handle, message, is_ansi, manner)
}

fn send_within(
    session: &Session,
    handle: u64,
    message: &Message,
    extra: u64,
    is_ansi: bool,
) -> u64 {
    const ANSWERED_AT: usize = 8;
    const ANSWER_AT: usize = 16;
    const NANOSECONDS_PER_MILLISECOND: u64 = 1_000_000;
    const ERROR_TIMEOUT: u32 = 1460;
    let Ok([_, limit]) = User::<[u32; 2]>::new(extra).read() else {
        return 0;
    };
    let end = monotonic_nanoseconds() + u64::from(limit) * NANOSECONDS_PER_MILLISECOND;
    let manner = Manner::WaitUntil(Deadline::Monotonic(end));
    let answer = send_to(session, handle, message, is_ansi, manner);
    let at = User::<u64>::new(extra);
    let _ = at.byte_offset(ANSWERED_AT).write(answer.is_some().into());
    let _ = at.byte_offset(ANSWER_AT).write(answer.unwrap_or(0));
    if answer.is_none() {
        set_last_error(ERROR_TIMEOUT);
    }
    answer.is_some().into()
}

pub(super) fn call(
    handle: u64,
    number: u32,
    wide: u64,
    long: u64,
    extra: u64,
    kind: u32,
    is_ansi: bool,
) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let message = Message::new(handle as u32, number, wide, long);
    match kind {
        KIND_DEFAULT | KIND_MENU | KIND_DESKTOP => window(session, handle).map_or(0, |handle| {
            default::answer(session, handle, &message, is_ansi)
        }),
        KIND_SEND | KIND_SEND_FAST => {
            send_to(session, handle, &message, is_ansi, Manner::Wait).unwrap_or(0)
        }
        KIND_PROCEDURE => window(session, handle).map_or(0, |handle| {
            messages::call_procedure(session, handle, &message, is_ansi, extra)
        }),
        KIND_SEND_TIMEOUT => send_within(session, handle, &message, extra, is_ansi),
        KIND_NOTIFY => send_to(session, handle, &message, is_ansi, Manner::Notify)
            .is_some()
            .into(),
        KIND_BROADCAST => 1,
        KIND_BEFORE_WINDOW | KIND_AFTER_WINDOW => hooks::run_next_around_window(session, &message),
        KIND_CALLBACK => {
            let Ok([address, data]) = User::<[u64; 2]>::new(extra).read() else {
                return 0;
            };
            const LATER: u64 = 1;
            let manner = match (address, data) {
                (0, LATER) => Manner::Queue,
                (0, _) => Manner::Notify,
                _ => Manner::Call(Routine { address, data }),
            };
            send_to(session, handle, &message, is_ansi, manner)
                .is_some()
                .into()
        }
        kind => {
            tracing::debug!(kind, number, "unknown kind of message call");
            0
        }
    }
}

fn start_timer(
    handle: u64,
    identifier: u64,
    milliseconds: u32,
    routine: u64,
    is_system: bool,
) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let owner = match handle {
        0 => current_thread_id(),
        handle => match session.windows.lock().get(handle as u32) {
            Some(window) => window.thread,
            None => return 0,
        },
    };
    session.threads.get(owner).map_or(0, |thread| {
        let queue = &thread.queue;
        queue.set_timer(handle as u32, identifier, milliseconds, routine, is_system)
    })
}

fn stop_timer(handle: u64, identifier: u64, is_system: bool) -> bool {
    session().is_some_and(|session| {
        let owner = match handle {
            0 => Some(current_thread_id()),
            handle => session
                .windows
                .lock()
                .get(handle as u32)
                .map(|window| window.thread),
        };
        owner
            .and_then(|owner| session.threads.get(owner))
            .is_some_and(|thread| {
                thread
                    .queue
                    .kill_timer(handle as u32, identifier, is_system)
            })
    })
}

pub(super) fn set_timer(
    handle: u64,
    identifier: u64,
    milliseconds: u32,
    routine: u64,
    _tolerance: u32,
) -> u64 {
    start_timer(handle, identifier, milliseconds, routine, false)
}

pub(super) fn kill_timer(handle: u64, identifier: u64) -> bool {
    stop_timer(handle, identifier, false)
}

pub(super) fn set_system_timer(handle: u64, identifier: u64, milliseconds: u32) -> u64 {
    start_timer(handle, identifier, milliseconds, 0, true)
}

pub(super) fn kill_system_timer(handle: u64, identifier: u64) -> bool {
    stop_timer(handle, identifier, true)
}

pub(super) fn last_position() -> u32 {
    session()
        .and_then(|session| threads::current(session).ok())
        .map_or(0, |thread| {
            crate::mouse::packed(*thread.last_point.lock()) as u32
        })
}

pub(super) fn wait_for_kinds(kinds: u32, milliseconds: u32) -> bool {
    const TAKES_OLD: u32 = 4;
    let answer = wait_for_objects(0, User::new(0), milliseconds, kinds, TAKES_OLD);
    answer != WAIT_FAILED
}

pub(super) fn next_or_peek(
    to: User<Message>,
    window: u64,
    first: u32,
    last: u32,
    flags: u32,
    waits: bool,
) -> i32 {
    if waits {
        next(to, window, first, last)
    } else {
        peek(to, window, first, last, flags, 0).into()
    }
}
