use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{User, set_last_error};

use super::{session, window};
use crate::geometry::{Point, Rect};
use crate::input::{Hotkey, WM_LBUTTONDOWN};
use crate::messages::{Input, Tracked, send_structure};
use crate::mouse::MouseInput;
use crate::threads;

const ERROR_INVALID_PARAMETER: u32 = 87;

pub(super) fn confine(area: User<Rect>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let area = match area.given().map(|area| area.read()) {
        Some(Ok(area)) => Some(area),
        Some(Err(_)) => return false,
        None => None,
    };
    session.input.confine(session, area);
    true
}

pub(super) fn confines(to: User<Rect>) -> bool {
    session().is_some_and(|session| {
        let area = session.input.confines().unwrap_or(session.screen());
        to.write(area).is_ok()
    })
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct PastPoint {
    x: i32,
    y: i32,
    time: u32,
    _padding: u32,
    extra: u64,
}

unsafe impl Plain for PastPoint {}

pub(super) fn past_points(
    len: u32,
    known: User<PastPoint>,
    to: User<PastPoint>,
    count: i32,
    _resolution: u32,
) -> i32 {
    const FAILED: i32 = -1;
    const ERROR_POINT_NOT_FOUND: u32 = 1171;
    let (Some(session), Ok(known)) = (session(), known.read()) else {
        return FAILED;
    };
    if len as usize != size_of::<PastPoint>() {
        set_last_error(ERROR_INVALID_PARAMETER);
        return FAILED;
    }
    let trail = session.input.trail();
    let is_known = |&(at, time): &(Point, u32)| {
        (at.x, at.y) == (known.x, known.y) && (known.time == 0 || known.time == time)
    };
    let Some(first) = trail.iter().position(is_known) else {
        set_last_error(ERROR_POINT_NOT_FOUND);
        return FAILED;
    };
    let points: Vec<PastPoint> = trail[first..]
        .iter()
        .take(count.max(0) as usize)
        .map(|&(at, time)| PastPoint {
            x: at.x,
            y: at.y,
            time,
            _padding: 0,
            extra: 0,
        })
        .collect();
    match to.write_all(&points) {
        Ok(()) => points.len() as i32,
        Err(_) => FAILED,
    }
}

pub(super) fn is_drag(_handle: u64, at: u64) -> bool {
    const REACH: i32 = 4;
    let start = Point {
        x: at as u32 as i32,
        y: (at >> 32) as u32 as i32,
    };
    let Some(session) = session() else {
        return false;
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    loop {
        match thread.queue.wait_while_tracking(session) {
            Ok(Tracked::Input(Input::Mouse(MouseInput { number, point, .. }))) => {
                if number == WM_LBUTTONDOWN + 1 {
                    return false;
                }
                if (point.x - start.x).abs() > REACH || (point.y - start.y).abs() > REACH {
                    return true;
                }
            }
            Ok(Tracked::Input(Input::Key { .. }) | Tracked::Quit) | Err(_) => return false,
            Ok(_) => {}
        }
    }
}

pub(super) fn register_hotkey(handle: u64, identifier: i32, modifiers: u32, key: u32) -> bool {
    const ERROR_HOTKEY_ALREADY_REGISTERED: u32 = 1409;
    const NO_REPEAT: u32 = 0x4000;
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
    let is_new = session.input.add_hotkey(Hotkey {
        window: handle,
        thread: rikka_nt_kernel::subsystem::current_thread_id(),
        identifier,
        modifiers: modifiers & !NO_REPEAT,
        key: key as u8,
        repeats: modifiers & NO_REPEAT == 0,
    });
    if !is_new {
        set_last_error(ERROR_HOTKEY_ALREADY_REGISTERED);
    }
    is_new
}

pub(super) fn unregister_hotkey(handle: u64, identifier: i32) -> bool {
    const ERROR_HOTKEY_NOT_REGISTERED: u32 = 1419;
    let is_known = session().is_some_and(|session| {
        let thread = rikka_nt_kernel::subsystem::current_thread_id();
        session
            .input
            .remove_hotkey(handle as u32, thread, identifier)
    });
    if !is_known {
        set_last_error(ERROR_HOTKEY_NOT_REGISTERED);
    }
    is_known
}

pub(super) fn message_source(to: User<[u32; 2]>) -> bool {
    const MOUSE: u32 = 2;
    const HARDWARE: u32 = 1;
    to.write([MOUSE, HARDWARE]).is_ok()
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Drop {
    source: u64,
    sink: u64,
    format: u32,
    padding: u32,
    data: u64,
    at: Point,
    control: u32,
    more_padding: u32,
}

unsafe impl Plain for Drop {}

pub(super) fn drag_object(_parent: u64, from: u64, format: u32, data: u64, cursor: u64) -> u32 {
    const WM_DROPOBJECT: u32 = 0x022a;
    const WM_QUERYDROPOBJECT: u32 = 0x022b;
    let Some(session) = session() else {
        return 0;
    };
    let Ok(thread) = threads::current(session) else {
        return 0;
    };
    let before = session.cursors.selected();
    let offer = |number: u32, at: Point| {
        let sink = session.windows.lock().under(at)?;
        let origin = {
            let windows = session.windows.lock();
            windows.get(sink)?.client.origin()
        };
        let drop = Drop {
            source: from,
            sink: sink.into(),
            format,
            padding: 0,
            data,
            at: Point {
                x: at.x - origin.x,
                y: at.y - origin.y,
            },
            control: 0,
            more_padding: 0,
        };
        Some(send_structure(session, sink, number, 0, drop).0)
    };
    let answer = loop {
        match thread.queue.wait_while_tracking(session) {
            Ok(Tracked::Input(Input::Mouse(MouseInput { number, point, .. }))) => {
                let takes = offer(WM_QUERYDROPOBJECT, point).unwrap_or_default();
                if number == WM_LBUTTONDOWN + 1 {
                    break match takes {
                        0 => 0,
                        _ => offer(WM_DROPOBJECT, point).unwrap_or_default(),
                    };
                }
                let shown = match takes {
                    0 => before,
                    1 => cursor as u32,
                    other => other as u32,
                };
                session.cursors.select(session, shown);
            }
            Ok(Tracked::Input(Input::Key { .. }) | Tracked::Quit) | Err(_) => break 0,
            Ok(_) => {}
        }
    };
    session.cursors.select(session, before);
    answer as u32
}
