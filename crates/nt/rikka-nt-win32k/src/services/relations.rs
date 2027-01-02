use rikka_nt_abi::{NtStatus, Plain};
use rikka_nt_kernel::subsystem::{DONE, Reply, User};

use super::{session, window};
use crate::activation;
use crate::display::Overlay;
use crate::geometry::Point;
use crate::messages::send;
use crate::position::{self, SHOW_HIDE, SHOW_UNACTIVATED};
use crate::session::Session;
use crate::shell_hooks::news;
use crate::windows::{Look, STYLE_VISIBLE, Window};

fn with_window<T: Default>(handle: u64, use_it: impl FnOnce(&mut Window) -> T) -> T {
    let Some(session) = session() else {
        return T::default();
    };
    let Some(handle) = window(session, handle) else {
        return T::default();
    };
    session
        .windows
        .lock()
        .get_mut(handle)
        .map(use_it)
        .unwrap_or_default()
}

pub(super) fn help(handle: u64) -> u32 {
    with_window(handle, |window| window.help)
}

pub(super) fn set_help(handle: u64, help: u32) -> bool {
    with_window(handle, |window| {
        window.help = help;
        true
    })
}

pub(super) fn affinity(handle: u64, to: User<u32>) -> bool {
    let affinity = with_window(handle, |window| Some(window.affinity));
    affinity.is_some_and(|affinity| to.write(affinity).is_ok())
}

pub(super) fn set_affinity(handle: u64, affinity: u32) -> bool {
    with_window(handle, |window| {
        window.affinity = affinity;
        true
    })
}

pub(super) fn show_owned(handle: u64, is_shown: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(owner) = window(session, handle) else {
        return false;
    };
    let owned: Vec<u32> = {
        let mut windows = session.windows.lock();
        let wanted = |window: &&Window| {
            let is_visible = window.style & STYLE_VISIBLE != 0;
            window.owner == owner
                && if is_shown {
                    window.is_hidden_by_owner
                } else {
                    is_visible
                }
        };
        let owned: Vec<u32> = windows
            .iter()
            .filter(wanted)
            .map(|window| window.handle)
            .collect();
        for handle in &owned {
            if let Some(window) = windows.get_mut(*handle) {
                window.is_hidden_by_owner = !is_shown;
            }
        }
        owned
    };
    let how = if is_shown {
        SHOW_UNACTIVATED
    } else {
        SHOW_HIDE
    };
    for handle in owned {
        position::show(session, handle, how);
    }
    true
}

pub(super) fn real_child_at(parent: u64, at: u64) -> u64 {
    const GROUP_BOX: u32 = 7;
    const BUTTON_KIND: u32 = 0x0f;
    const BUTTON_FUNCTION: u16 = 0x02a1;
    const FUNCTION_MASK: u16 = 0x2fff;
    let Some(session) = session() else {
        return 0;
    };
    let windows = session.windows.lock();
    let Some(parent) = windows.get(parent as u32) else {
        return 0;
    };
    let point = Point {
        x: at as u32 as i32 + parent.client.left,
        y: (at >> 32) as u32 as i32 + parent.client.top,
    };
    if !parent.client.contains(point) {
        return 0;
    }
    let is_group = |child: &Window| {
        child.function & FUNCTION_MASK == BUTTON_FUNCTION && child.style & BUTTON_KIND == GROUP_BOX
    };
    let children = parent
        .children
        .iter()
        .filter_map(|child| windows.get(*child));
    let hit: Vec<&Window> = children
        .filter(|child| child.style & STYLE_VISIBLE != 0 && child.contains(point))
        .collect();
    let found = hit
        .iter()
        .find(|child| !is_group(child))
        .or_else(|| hit.first());
    found.map_or(parent.handle.into(), |child| child.handle.into())
}

pub(super) fn list_information(handle: u64) -> u32 {
    const LB_GETLISTBOXINFO: u32 = 0x01b2;
    asked(handle, LB_GETLISTBOXINFO, 0) as u32
}

pub(super) fn combo_information(handle: u64, to: u64) -> bool {
    const CB_GETCOMBOBOXINFO: u32 = 0x0164;
    let Some(session) = session() else {
        return false;
    };
    let message = crate::messages::Message::new(handle as u32, CB_GETCOMBOBOXINFO, 0, to);
    let Some(handle) = window(session, handle) else {
        return false;
    };
    crate::messages::send_from_program(
        session,
        handle,
        &message,
        false,
        crate::messages::Manner::Wait,
    )
    .is_some_and(|answer| answer != 0)
}

fn asked(handle: u64, number: u32, wide: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    window(session, handle).map_or(0, |handle| send(session, handle, number, wide, 0))
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Property {
    value: u64,
    name: u32,
    _padding: u32,
}

unsafe impl Plain for Property {}

pub(super) fn properties(
    handle: u64,
    capacity: u32,
    to: User<Property>,
    needed: User<u32>,
) -> Reply {
    let session = Session::current()?;
    let properties: Vec<Property> = {
        let windows = session.windows.lock();
        let window = windows
            .resolve(handle as u32)
            .and_then(|handle| windows.get(handle))
            .ok_or(NtStatus::INVALID_HANDLE)?;
        let of_window = window.properties.iter();
        of_window
            .map(|(name, value)| Property {
                value: *value,
                name: (*name).into(),
                _padding: 0,
            })
            .collect()
    };
    needed.write(properties.len() as u32)?;
    if properties.len() > capacity as usize {
        return Err(NtStatus::BUFFER_TOO_SMALL);
    }
    to.write_all(&properties)?;
    DONE
}

pub(super) fn switch_to(handle: u64, _is_by_key: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    match window(session, handle) {
        Some(handle) => {
            activation::activate(session, handle, false);
            true
        }
        None => false,
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct Flash {
    len: u32,
    _padding: u32,
    window: u64,
    flags: u32,
    count: u32,
    time: u32,
    _end: u32,
}

unsafe impl Plain for Flash {}

pub(super) fn flash(request: User<Flash>) -> bool {
    const STOPS: u32 = 0;
    let (Some(session), Ok(request)) = (session(), request.read()) else {
        return false;
    };
    let Some(handle) = window(session, request.window) else {
        return false;
    };
    let is_active = session.windows.lock().foreground == handle;
    if !is_active && request.flags != STOPS {
        session.display.demand_attention(handle);
        session.shell_hooks.tell(session, news::FLASHES, handle);
    }
    is_active
}

pub(super) fn print(handle: u64, dc: u32, flags: u32) -> bool {
    const ONLY_CLIENT: u32 = 1;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    crate::paint::update_now(session, handle);
    let (area, sheets) = {
        let windows = session.windows.lock();
        let (Some(window), Some(sheet), Some(corner)) = (
            windows.get(handle),
            windows.sheet_of(handle),
            windows.shown_origin(handle),
        ) else {
            return false;
        };
        let area = if flags & ONLY_CLIENT != 0 {
            window.client
        } else {
            window.rect
        };
        let Some(surface) = session.display.surface(sheet.handle) else {
            return true;
        };
        let own = Overlay {
            surface,
            look: Look::default(),
        };
        let mut sheets = vec![(own, sheet.rect.origin(), area)];
        let parts = position::parts_of(session, &windows, handle).into_iter();
        let inside = parts.filter(|part| part.window != handle && part.is_visible);
        sheets.extend(inside.filter_map(|part| {
            let seen = part.clip.offset(corner).intersection(&area);
            Some((part.overlay?, part.rect.offset(corner).origin(), seen))
        }));
        (area, sheets)
    };
    let Some(canvas) = session.gdi.canvas(session, dc) else {
        return true;
    };
    for (sheet, at, seen) in sheets {
        if seen.is_empty() {
            continue;
        }
        let from = seen.offset(at.negated());
        let pixels: Vec<u32> = {
            let surface = sheet.surface.lock();
            (from.top..from.bottom)
                .flat_map(|y| (from.left..from.right).map(move |x| Point { x, y }))
                .map(|at| sheet.look.shade(surface.read(at.x, at.y), at))
                .collect()
        };
        let to = canvas.place(seen.offset(area.origin().negated()));
        canvas.compose(session, to, &pixels, seen.width(), seen.height());
    }
    true
}

pub(super) fn show_later(handle: u64, how: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    window(session, handle).is_some_and(|handle| {
        let owner = session
            .windows
            .lock()
            .get(handle)
            .map(|window| window.thread);
        let thread = owner.and_then(|owner| session.threads.get(owner));
        thread
            .map(|thread| {
                thread
                    .queue
                    .post_task(crate::tasks::Task::Show(handle, how));
            })
            .is_some()
    })
}

pub(super) fn icon(handle: u64, kind: u32) -> u64 {
    const WM_GETICON: u32 = 0x007f;
    const BIG: u32 = 1;
    match asked(handle, WM_GETICON, kind.into()) {
        0 => {
            const ICON: i32 = -14;
            const SMALL_ICON: i32 = -34;
            let index = if kind == BIG { ICON } else { SMALL_ICON };
            super::classes::picture(handle, index)
        }
        icon => icon,
    }
}
