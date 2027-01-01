use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{ObjectRef, User, process_id, set_last_error};

use super::menus::refresh_frame;
use super::{session, window};
use crate::child_frame;
use crate::geometry::{Point, Rect};
use crate::position::{self, NO_ACTIVATE, NO_ORDER, WindowPosition};
use crate::windows::{STYLE_CHILD, STYLE_VISIBLE, ShellRole};

const ERROR_ACCESS_DENIED: u32 = 5;
const ERROR_INVALID_PARAMETER: u32 = 87;
const ERROR_INVALID_FLAGS: u32 = 1004;

fn fail(error: u32) -> bool {
    set_last_error(error);
    false
}

pub(super) fn minimize_or_maximize(handle: u64, how: u32, _flags: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    const GIVE_WAY: u32 = 0xcc;
    let how = match how {
        GIVE_WAY => position::SHOW_NO_ACTIVATE,
        how => how,
    };
    match window(session, handle) {
        Some(handle) => {
            position::show(session, handle, how);
            true
        }
        None => false,
    }
}

pub(super) fn arrange_minimized(handle: u64) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    match window(session, handle) {
        Some(handle) => child_frame::arrange_minimized(session, handle),
        None => 0,
    }
}

pub(super) fn set_internal(handle: u64, how: u32, area: User<Rect>, _icon: User<Point>) -> bool {
    const MOST: u32 = 11;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    if how > MOST {
        return fail(ERROR_INVALID_FLAGS);
    }
    if let Some(area) = area.given() {
        let Ok(area) = area.read() else {
            return fail(ERROR_INVALID_PARAMETER);
        };
        let wanted = WindowPosition {
            x: area.left,
            y: area.top,
            width: area.width(),
            height: area.height(),
            flags: NO_ORDER | NO_ACTIVATE,
            ..WindowPosition::default()
        };
        position::set(session, handle, wanted, None);
    }
    position::show(session, handle, how);
    true
}

pub(super) fn move_or_size(handle: u64, _at: u64, operation: u32) -> bool {
    const MOVE: u32 = 9;
    const FIRST_EDGE: u32 = 1;
    const TO_HIT: u32 = 9;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let can_move = {
        let windows = session.windows.lock();
        let window = windows.get(handle);
        window.is_some_and(|window| {
            window.style & (STYLE_CHILD | STYLE_VISIBLE) == STYLE_VISIBLE
                && window.process == process_id()
        })
    };
    if !can_move {
        return fail(ERROR_INVALID_PARAMETER);
    }
    match operation {
        MOVE => session.display.start_move(handle),
        FIRST_EDGE..MOVE => session.display.start_resize(handle, operation + TO_HIT),
        _ => return fail(ERROR_INVALID_PARAMETER),
    }
    true
}

pub(super) fn update_client(handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    match window(session, handle) {
        Some(handle) => {
            refresh_frame(session, handle);
            true
        }
        None => false,
    }
}

pub(super) fn mark_visible(handle: u64, is_visible: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        if is_visible {
            window.style |= STYLE_VISIBLE;
        } else {
            window.style &= !STYLE_VISIBLE;
        }
    }
    windows.publish(&session.desktop, handle);
    true
}

pub(super) fn accept(handle: u64) -> bool {
    session().is_some_and(|session| window(session, handle).is_some())
}

pub(super) fn is_usual(handle: u64) -> bool {
    accept(handle);
    false
}

pub(super) fn block_end(handle: u64, reason: User<u16>) -> bool {
    const MOST: usize = 256;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let Ok(reason) = crate::text::read_terminated(reason.address(), false) else {
        return fail(ERROR_INVALID_PARAMETER);
    };
    let reason: String = reason.chars().take(MOST).collect();
    let mut windows = session.windows.lock();
    match windows.get_mut(handle) {
        Some(window) if window.process == process_id() => {
            window.blocks_end = Some(reason);
            true
        }
        _ => {
            drop(windows);
            fail(ERROR_ACCESS_DENIED)
        }
    }
}

pub(super) fn allow_end(handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    let window = windows.get_mut(handle);
    let had_reason = window.and_then(|window| window.blocks_end.take()).is_some();
    drop(windows);
    had_reason || fail(ERROR_INVALID_PARAMETER)
}

pub(super) fn why_no_end(handle: u64, to: User<u16>, count: User<u32>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let reason = {
        let windows = session.windows.lock();
        let window = windows.get(handle);
        window.and_then(|window| window.blocks_end.clone())
    };
    let (Some(reason), Ok(room)) = (reason, count.read()) else {
        return fail(ERROR_INVALID_PARAMETER);
    };
    let units: Vec<u16> = reason.encode_utf16().chain([0]).collect();
    if to.address() != 0 && (room as usize) < units.len() {
        return fail(ERROR_INVALID_PARAMETER);
    }
    if to.address() != 0 && to.write_all(&units).is_err() {
        return fail(ERROR_INVALID_PARAMETER);
    }
    count.write(units.len() as u32).is_ok()
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Action {
    kinds: u32,
    modifiers: u32,
    is_visible: u32,
    at: Point,
    size: Point,
    padding: u32,
    after: u64,
    state: u32,
    normal: Rect,
}

unsafe impl Plain for Action {}

pub(super) fn apply(handle: u64, action: User<Action>) -> bool {
    use crate::position::{
        HIDE, NO_MOVE, NO_SIZE, SHOW, SHOW_MAXIMIZED, SHOW_MINIMIZED, SHOW_NORMAL,
    };
    const VISIBILITY: u32 = 0x01;
    const POSITION: u32 = 0x02;
    const SIZE: u32 = 0x04;
    const ORDER: u32 = 0x08;
    const ACTIVATES: u32 = 0x10;
    const STATE: u32 = 0x20;
    const NORMAL_AREA: u32 = 0x40;
    const KNOWN: u32 = 0x01ff;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let Ok(action) = action.read() else {
        return fail(ERROR_INVALID_PARAMETER);
    };
    let has = |kind: u32| action.kinds & kind != 0;
    let is_top = session.windows.lock().top_level(handle) == handle;
    if action.kinds & !KNOWN != 0 || !is_top {
        return fail(ERROR_INVALID_PARAMETER);
    }
    if has(STATE) {
        let how = match action.state {
            0 => SHOW_NORMAL,
            1 => SHOW_MAXIMIZED,
            2 => SHOW_MINIMIZED,
            _ => return fail(ERROR_INVALID_PARAMETER),
        };
        position::show(session, handle, how);
    }
    if has(NORMAL_AREA)
        && let Some(window) = session.windows.lock().get_mut(handle)
    {
        window.normal = action.normal;
    }
    let mut flags = 0;
    for (kind, absent) in [
        (POSITION, NO_MOVE),
        (SIZE, NO_SIZE),
        (ORDER, NO_ORDER),
        (ACTIVATES, NO_ACTIVATE),
    ] {
        flags |= if has(kind) { 0 } else { absent };
    }
    if has(VISIBILITY) {
        flags |= if action.is_visible != 0 { SHOW } else { HIDE };
    }
    let wanted = WindowPosition {
        after: action.after,
        x: action.at.x,
        y: action.at.y,
        width: action.size.x,
        height: action.size.y,
        flags,
        ..WindowPosition::default()
    };
    position::set(session, handle, wanted, None)
}

pub(super) fn arrange(
    handle: u64,
    after: u64,
    area: User<Rect>,
    flags: u32,
    _how: u32,
    _more: u64,
) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let Ok(area) = area.read() else {
        return fail(ERROR_INVALID_PARAMETER);
    };
    let wanted = WindowPosition {
        after,
        x: area.left,
        y: area.top,
        width: area.width(),
        height: area.height(),
        flags,
        ..WindowPosition::default()
    };
    position::set(session, handle, wanted, None)
}

pub(super) fn let_go() -> bool {
    if let Some(session) = session() {
        let mut windows = session.windows.lock();
        windows.change_attention(|attention| {
            attention.active = 0;
            attention.focus = 0;
        });
    }
    true
}

pub(super) fn monitor_area(handle: u64, monitor: u64, _is_work: u32, to: User<Rect>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let is_known = window(session, handle).is_some() && monitor == u64::from(session.monitor());
    is_known && to.write(session.screen()).is_ok() || fail(ERROR_INVALID_PARAMETER)
}

pub(super) fn process_handle(handle: u64, access: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let process = {
        let windows = session.windows.lock();
        windows.get(handle).map_or(0, |window| window.process)
    };
    ObjectRef::process(process).map_or(0, |process| process.open(access).0)
}

pub(super) fn is_on_desktop_of(handle: u64, thread: u32) -> bool {
    let is_known = session().is_some_and(|session| {
        window(session, handle).is_some() && session.threads.get(thread).is_some()
    });
    is_known || fail(ERROR_INVALID_PARAMETER)
}

pub(super) fn receiver(thread: u32) -> u64 {
    if !session().is_some_and(|session| session.threads.get(thread).is_some()) {
        fail(ERROR_INVALID_PARAMETER);
    }
    0
}

fn keep_shell_window(role: ShellRole, handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let handle = match handle {
        0 => 0,
        handle => match window(session, handle) {
            Some(handle) => handle,
            None => return false,
        },
    };
    session
        .windows
        .lock()
        .assign_shell_role(&session.shared, &session.desktop, role, handle)
}

pub(super) fn set_shell(handle: u64, _list: u64) -> bool {
    keep_shell_window(ShellRole::Shell, handle)
}

pub(super) fn set_program_manager(handle: u64) -> bool {
    keep_shell_window(ShellRole::ProgramManager, handle)
}

pub(super) fn set_task_manager(handle: u64) -> bool {
    keep_shell_window(ShellRole::TaskManager, handle)
}

pub(super) fn set_foreground_for(handle: u64) -> bool {
    super::windows::set_foreground(handle)
}
