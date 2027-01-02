use rikka_nt_abi::{Handle, NtStatus, Plain, UnicodeString};
use rikka_nt_kernel::subsystem::{
    DONE, Reply, User, add_global_atom, call_user, current_thread_id, find_global_atom, process_id,
    set_last_error,
};

use super::classes::class_atom;
use super::{session, window};
use crate::activation;
use crate::app_frame::AppFrame;
use crate::create::{self, MESSAGE_PARENT, Request};
use crate::display::Arrangement;
use crate::events::{self, event, object};
use crate::geometry::{Point, Rect};
use crate::messages::{WM_CANCELMODE, WM_ENABLE, send, send_structure};
use crate::paint;
use crate::position::{self, WindowPosition};
use crate::procedures::Procedure;
use crate::session::{DESKTOP_PROCESS, Session};
use crate::standing::WantedStanding;
use crate::tasks::Task;
use crate::text::{LargeString, NameOrAtom, read_name, write_terminated};
use crate::windows::{
    EXTENDED_LAYERED, EXTENDED_TRANSPARENT, STYLE_CHILD, STYLE_DISABLED, STYLE_MAXIMIZED,
    STYLE_MINIMIZED, STYLE_VISIBLE,
};

const ERROR_CANNOT_FIND_CLASS: u32 = 1407;
const ERROR_INVALID_INDEX: u32 = 1413;
const WM_STYLECHANGING: u32 = 0x007c;
const WM_STYLECHANGED: u32 = 0x007d;

fn large_name(at: u64) -> Result<Option<NameOrAtom>, NtStatus> {
    if at == 0 {
        return Ok(None);
    }
    if at < 0x1_0000 {
        return Ok(Some(NameOrAtom::Atom(at as u16)));
    }
    let string = User::<LargeString>::new(at).read()?;
    if string.len == 0 && string.buffer < 0x1_0000 {
        return Ok(Some(NameOrAtom::Atom(string.buffer as u16)));
    }
    string.text().map(|text| Some(NameOrAtom::Name(text)))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create(
    extended_style: u32,
    class: u64,
    version: u64,
    title: u64,
    style: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    parent: u64,
    menu: u64,
    instance: u64,
    parameter: u64,
    band: u32,
    _subsystem_version: u32,
    traits: u32,
    _context: u64,
) -> u64 {
    const SHELL_MANAGED: u32 = 1;
    const APP_FRAME: u32 = 2;
    let Some(session) = session() else {
        return 0;
    };
    let names =
        || Ok::<_, NtStatus>((large_name(class)?, large_name(version)?, large_name(title)?));
    let (class_name, version, title) = match names() {
        Ok(names) => names,
        Err(status) => {
            tracing::debug!(%status, "unreadable name of window");
            return 0;
        }
    };
    let id = version
        .as_ref()
        .or(class_name.as_ref())
        .and_then(|name| class_atom(session, name, false))
        .and_then(|atom| {
            let windows = session.windows.lock();
            windows.classes.find(atom, instance)
        });
    let Some(id) = id else {
        let at = crate::threads::client_field::<u64>(0xd0)
            .read()
            .unwrap_or(0);
        let words = User::<[u32; 2]>::new(at).read();
        tracing::debug!(?class_name, ?words, "unknown window class");
        set_last_error(ERROR_CANNOT_FIND_CLASS);
        return 0;
    };
    let class_name = match class_name {
        Some(NameOrAtom::Name(name)) => name,
        Some(NameOrAtom::Atom(atom)) => session.windows.lock().atoms.text(atom),
        None => String::new(),
    };
    let title = title.map(|title| match title {
        NameOrAtom::Name(title) => title,
        NameOrAtom::Atom(atom) => format!("\u{ffff}{}", char::from_u32(atom.into()).unwrap_or(' ')),
    });
    let request = Request {
        standing: WantedStanding {
            band: (band != 0).then_some(band),
            is_shell_managed: traits & SHELL_MANAGED != 0,
        },
        app_frame: (traits & APP_FRAME != 0).then(AppFrame::default),
        class: id,
        class_name,
        title,
        style,
        extended_style,
        x,
        y,
        width,
        height,
        parent,
        menu,
        instance,
        parameter,
    };
    match create::create(session, request) {
        Ok(handle) => handle.into(),
        Err(0) => 0,
        Err(error) => {
            tracing::debug!(error, "failed to create window");
            set_last_error(error);
            0
        }
    }
}

pub(super) fn destroy(handle: u64) -> bool {
    session().is_some_and(|session| {
        window(session, handle).is_some_and(|handle| create::destroy(session, handle))
    })
}

pub(super) fn show(handle: u64, how: u32) -> bool {
    session().is_some_and(|session| {
        window(session, handle).is_some_and(|handle| position::show(session, handle, how))
    })
}

pub(super) fn set_position(
    handle: u64,
    after: u64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: u32,
) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let wanted = WindowPosition {
        after: i64::from(after as i32) as u64,
        x,
        y,
        width,
        height,
        flags,
        ..WindowPosition::default()
    };
    position::set(session, handle, wanted, None)
}

pub(super) fn move_to(handle: u64, x: i32, y: i32, width: i32, height: i32, redraws: bool) -> bool {
    let mut flags = position::NO_ORDER | position::NO_ACTIVATE;
    if !redraws {
        flags |= position::NO_REDRAW;
    }
    set_position(handle, 0, x, y, width, height, flags)
}

pub(super) fn begin_deferred(_count: i32) -> u64 {
    session().map_or(0, |session| {
        let mut deferred = session.deferred.lock();
        deferred.next += 1;
        let key = deferred.next;
        deferred.batches.insert(key, Vec::new());
        key
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn defer_position(
    batch: u64,
    handle: u64,
    after: u64,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: u32,
    _band: u32,
    _reserved: u32,
) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let mut deferred = session.deferred.lock();
    match deferred.batches.get_mut(&batch) {
        Some(moves) => {
            moves.push(WindowPosition {
                window: handle,
                after: i64::from(after as i32) as u64,
                x,
                y,
                width,
                height,
                flags,
                ..WindowPosition::default()
            });
            batch
        }
        None => 0,
    }
}

pub(super) fn end_deferred(batch: u64, _is_asynchronous: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let moves = session.deferred.lock().batches.remove(&batch);
    let Some(moves) = moves else {
        return false;
    };
    for wanted in moves {
        position::set(session, wanted.window as u32, wanted, None);
    }
    true
}

pub(super) fn top_level(handle: u64) -> u64 {
    const ROOT: u32 = 2;
    ancestor(handle, ROOT)
}

pub(super) fn ancestor(handle: u64, kind: u32) -> u64 {
    const PARENT: u32 = 1;
    const ROOT: u32 = 2;
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    if handle == session.root() {
        return 0;
    }
    let windows = session.windows.lock();
    let found = match kind {
        PARENT => windows.get(handle).map_or(0, |window| window.parent),
        ROOT => windows.top_level(handle),
        _ => {
            let mut at = windows.top_level(handle);
            while let Some(owner) = windows
                .get(at)
                .map(|window| window.owner)
                .filter(|owner| *owner != 0)
            {
                at = windows.top_level(owner);
            }
            at
        }
    };
    found.into()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn list(
    _desktop: Handle,
    first: u64,
    with_children: bool,
    _hides_immersive: bool,
    thread: u32,
    capacity: u32,
    to: User<u64>,
    needed: User<u32>,
) -> Reply {
    let session = Session::current()?;
    let windows = session.windows.lock();
    let start = if first == 0 {
        session.root()
    } else {
        windows
            .resolve(first as u32)
            .ok_or(NtStatus::INVALID_HANDLE)?
    };
    let children = |window: u32| windows.get(window).map(|window| &window.children[..]);
    let listed = if first == 0 || with_children {
        children(start).unwrap_or_default()
    } else {
        let parent = windows.get(start).map_or(0, |window| window.parent);
        let siblings = children(parent).unwrap_or_default();
        let at = siblings.iter().position(|sibling| *sibling == start);
        at.map_or(&[][..], |at| &siblings[at..])
    };
    let mut found: Vec<u64> = Vec::new();
    let mut waiting: Vec<u32> = listed.iter().rev().copied().collect();
    while let Some(handle) = waiting.pop() {
        let Some(window) = windows.get(handle) else {
            continue;
        };
        if thread == 0 || window.thread == thread {
            found.push(handle.into());
        }
        if with_children {
            waiting.extend(window.children.iter().rev());
        }
    }
    drop(windows);
    const END: u64 = 1;
    found.push(END);
    needed.write(found.len() as u32)?;
    if found.len() > capacity as usize {
        return Err(NtStatus(0xc000_0023));
    }
    to.write_all(&found)?;
    DONE
}

pub(super) fn find(
    parent: u64,
    after: u64,
    class: User<UnicodeString>,
    title: User<UnicodeString>,
    _kind: u32,
) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let wanted = class
        .given()
        .and_then(|class| read_name(class).ok())
        .filter(|name| *name != NameOrAtom::Atom(0));
    let wanted = wanted.map(|name| class_atom(session, &name, false));
    if wanted == Some(None) {
        return 0;
    }
    let atom = wanted.flatten();
    let title = title.given().and_then(|title| {
        let string = title.read().ok()?;
        if string.buffer == 0 {
            return None;
        }
        match read_name(title).ok()? {
            NameOrAtom::Name(title) => Some(title),
            NameOrAtom::Atom(_) => Some(String::new()),
        }
    });
    let windows = session.windows.lock();
    let parent = match parent {
        0 => session.root(),
        MESSAGE_PARENT => session.message_root(),
        parent => parent as u32,
    };
    let Some(siblings) = windows.get(parent).map(|parent| &parent.children) else {
        return 0;
    };
    let start = match after {
        0 => 0,
        after => siblings
            .iter()
            .position(|&sibling| sibling == after as u32)
            .map_or(siblings.len(), |index| index + 1),
    };
    siblings[start..]
        .iter()
        .filter_map(|&handle| windows.get(handle))
        .find(|window| {
            let has_class = atom.is_none_or(|atom| {
                windows
                    .classes
                    .get(window.class)
                    .is_some_and(|class| class.base_atom == atom || class.atom == atom)
            });
            has_class && title.as_ref().is_none_or(|title| *title == window.title)
        })
        .map_or(0, |window| window.handle.into())
}

pub(super) fn set_extended_style(session: &Session, handle: u32, change: fn(u32) -> u32) {
    let before = {
        let windows = session.windows.lock();
        windows.get(handle).map(|window| window.extended_style)
    };
    if let Some(before) = before {
        change_style(session, handle, EXTENDED_STYLE, change(before));
    }
}

fn change_style(session: &Session, handle: u32, index: i32, value: u32) -> u32 {
    let is_extended = index == EXTENDED_STYLE;
    let read = || {
        let windows = session.windows.lock();
        windows.get(handle).map_or(0, |window| {
            if is_extended {
                window.extended_style
            } else {
                window.style
            }
        })
    };
    let before = read();
    let wide = i64::from(index) as u64;
    let [_, after] = send_structure(session, handle, WM_STYLECHANGING, wide, [before, value]).1;
    let mut joined = None;
    {
        let mut windows = session.windows.lock();
        if let Some(window) = windows.get_mut(handle) {
            if is_extended {
                if window.extended_style & !after & EXTENDED_LAYERED != 0 {
                    window.look.forget_layering();
                    joined = std::mem::take(&mut window.is_apart).then_some(window.rect);
                }
                window.extended_style = after;
            } else {
                window.style = after;
            }
        }
        windows.publish(&session.desktop, handle);
    }
    if is_extended && (before ^ after) & EXTENDED_LAYERED != 0 {
        position::refresh_look(session, handle);
    }
    if let Some(rect) = joined {
        position::update_parts(session, handle);
        paint::invalidate(session, handle, rect.into(), true, true);
    }
    send_structure(session, handle, WM_STYLECHANGED, wide, [before, after]);
    before
}

const PROCEDURE: i32 = -4;
const INSTANCE: i32 = -6;
const PARENT: i32 = -8;
const IDENTIFIER: i32 = -12;
const STYLE: i32 = -16;
const EXTENDED_STYLE: i32 = -20;
const USER_DATA: i32 = -21;
const THEME: i32 = -2;

fn exchange_long(
    session: &Session,
    handle: u32,
    index: i32,
    value: u64,
    is_ansi: bool,
    is_wide: bool,
) -> Option<u64> {
    if matches!(index, STYLE | EXTENDED_STYLE) {
        return Some(change_style(session, handle, index, value as u32).into());
    }
    if index >= 0 {
        let at = {
            let windows = session.windows.lock();
            let window = windows.get(handle)?;
            let len = if is_wide { 8 } else { 4 };
            if index as u32 + len > window.extra_len || window.extra == 0 {
                return None;
            }
            window.extra + index as u64
        };
        return if is_wide {
            let at = User::<u64>::new(at);
            let before = at.read().ok()?;
            at.write(value).ok()?;
            Some(before)
        } else {
            let at = User::<u32>::new(at);
            let before = at.read().ok()?;
            at.write(value as u32).ok()?;
            Some(before.into())
        };
    }
    let mut windows = session.windows.lock();
    if index == PROCEDURE {
        let new = windows.procedures.behind(value).unwrap_or(Procedure {
            address: value,
            is_ansi,
        });
        let window = windows.get_mut(handle)?;
        let before = Procedure {
            address: std::mem::replace(&mut window.procedure, new.address),
            is_ansi: std::mem::replace(&mut window.is_ansi, new.is_ansi),
        };
        windows.publish(&session.desktop, handle);
        return Some(windows.told_procedure(&session.shared, &session.desktop, before, is_ansi));
    }
    let window = windows.get_mut(handle)?;
    let before = match index {
        INSTANCE => std::mem::replace(&mut window.instance, value),
        IDENTIFIER => std::mem::replace(&mut window.identifier, value),
        USER_DATA => std::mem::replace(&mut window.user_data, value),
        THEME => std::mem::replace(&mut window.theme, value),
        PARENT if window.style & STYLE_CHILD == 0 => {
            let before = std::mem::replace(&mut window.owner, value as u32);
            windows.publish(&session.desktop, handle);
            drop(windows);
            position::stand(session, handle);
            return Some(before.into());
        }
        PARENT => {
            drop(windows);
            return Some(set_parent(handle.into(), value));
        }
        _ => return None,
    };
    windows.publish(&session.desktop, handle);
    Some(before)
}

fn set_any_long(handle: u64, index: i32, value: u64, is_ansi: bool, is_wide: bool) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    exchange_long(session, handle, index, value, is_ansi, is_wide).unwrap_or_else(|| {
        set_last_error(ERROR_INVALID_INDEX);
        0
    })
}

pub(super) fn set_long(handle: u64, index: i32, value: i32, is_ansi: bool) -> u32 {
    set_any_long(handle, index, i64::from(value) as u64, is_ansi, false) as u32
}

pub(super) fn set_long_pointer(handle: u64, index: i32, value: u64, is_ansi: bool) -> u64 {
    set_any_long(handle, index, value, is_ansi, true)
}

pub(super) fn alter_style(handle: u64, wanted: u32, style: u32) -> bool {
    const ALTERABLE: u32 = 0x0030_023f;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mask = wanted & ALTERABLE;
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        window.style = window.style & !mask | style & mask;
    }
    windows.publish(&session.desktop, handle);
    true
}

pub(super) fn set_word(handle: u64, index: i32, value: u32) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(extra) = session
        .windows
        .lock()
        .get(handle as u32)
        .map(|window| window.extra)
        .filter(|extra| *extra != 0 && index >= 0)
    else {
        return 0;
    };
    let at = User::<u16>::new(extra + index as u64);
    let before = at.read().unwrap_or_default();
    let _ = at.write(value as u16);
    before.into()
}

pub(super) fn procedure_handle(_window: u64, flags: u32, address: u64) -> u64 {
    const FOR_WIDE: u32 = 2;
    let Some(session) = session() else {
        return 0;
    };
    let is_ansi = flags & FOR_WIDE != 0;
    let procedure = Procedure { address, is_ansi };
    let mut windows = session.windows.lock();
    windows.told_procedure(&session.shared, &session.desktop, procedure, !is_ansi)
}

pub(super) fn set_function(handle: u64, function: u16) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        window.function |= function;
    }
    windows.publish(&session.desktop, handle);
    true
}

pub(super) fn change_state(handle: u64, bits: u32, is_set: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        window.change_state(bits, is_set);
    }
    windows.publish(&session.desktop, handle);
    true
}

pub(super) fn set_state(handle: u64, bits: u32) -> bool {
    change_state(handle, bits, true)
}

pub(super) fn clear_state(handle: u64, bits: u32) -> bool {
    change_state(handle, bits, false)
}

pub(super) fn set_dialog(handle: u64, data: u64) -> bool {
    const POINTER_AT: u64 = 8;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    let Some(window) = windows.get_mut(handle) else {
        return false;
    };
    window.is_dialog = data != 0;
    let extra = window.extra;
    windows.publish(&session.desktop, handle);
    drop(windows);
    User::new(extra + POINTER_AT).write(data).is_ok()
}

pub(super) fn set_parent(handle: u64, parent: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let parent = match parent {
        0 => session.root(),
        MESSAGE_PARENT => session.message_root(),
        parent => parent as u32,
    };
    let (before, was_visible) = {
        let windows = session.windows.lock();
        if windows.get(parent).is_none() || windows.is_within(parent, handle) {
            return 0;
        }
        let Some(window) = windows.get(handle) else {
            return 0;
        };
        (window.parent, window.style & STYLE_VISIBLE != 0)
    };
    if was_visible {
        position::show(session, handle, position::SHOW_HIDE);
    }
    {
        let mut windows = session.windows.lock();
        let origin = |windows: &crate::windows::Windows, handle: u32| {
            windows
                .get(handle)
                .map_or(Point::default(), |window| window.client.origin())
        };
        let (from, to) = (origin(&windows, before), origin(&windows, parent));
        windows.reparent(&session.desktop, handle, parent);
        windows.share_input(handle, parent);
        let by = Point {
            x: to.x - from.x,
            y: to.y - from.y,
        };
        windows.translate(&session.desktop, handle, by);
    }
    position::update_parts(session, before);
    events::raise(session, event::PARENT_CHANGED, handle, object::WINDOW);
    if was_visible {
        position::show(session, handle, position::SHOW_SHOW);
    }
    before.into()
}

pub(super) fn child_at(parent: u64, at: u64, flags: u32) -> u64 {
    const SKIPS_HIDDEN: u32 = 1;
    const SKIPS_DISABLED: u32 = 2;
    const SKIPS_TRANSPARENT: u32 = 4;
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
    parent
        .children
        .iter()
        .filter_map(|&child| windows.get(child))
        .find(|child| {
            child.contains(point)
                && (flags & SKIPS_HIDDEN == 0 || child.style & STYLE_VISIBLE != 0)
                && (flags & SKIPS_DISABLED == 0 || child.style & STYLE_DISABLED == 0)
                && (flags & SKIPS_TRANSPARENT == 0
                    || child.extended_style & EXTENDED_TRANSPARENT == 0)
        })
        .map_or(parent.handle.into(), |child| child.handle.into())
}

pub(super) fn at_point(point: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let point = Point {
        x: point as u32 as i32,
        y: (point >> 32) as u32 as i32,
    };
    let found = session.windows.lock().under(point);
    found.map_or(0, u64::from)
}

pub(super) fn enable(handle: u64, is_enabled: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let is_new = {
        let windows = session.windows.lock();
        let is_disabled = windows
            .get(handle)
            .is_some_and(|window| window.style & STYLE_DISABLED != 0);
        is_disabled == is_enabled
    };
    if is_new && !is_enabled {
        send(session, handle, WM_CANCELMODE, 0, 0);
    }
    let was_disabled = {
        let mut windows = session.windows.lock();
        let Some(window) = windows.get_mut(handle) else {
            return false;
        };
        let was_disabled = window.style & STYLE_DISABLED != 0;
        if is_enabled {
            window.style &= !STYLE_DISABLED;
        } else {
            window.style |= STYLE_DISABLED;
        }
        windows.publish(&session.desktop, handle);
        was_disabled
    };
    if was_disabled == is_enabled {
        if !is_enabled && session.windows.lock().attention().focus == handle {
            activation::set_focus(session, 0);
        }
        send(session, handle, WM_ENABLE, is_enabled.into(), 0);
        events::raise(session, event::STATE_CHANGED, handle, object::WINDOW);
    }
    was_disabled
}

pub(super) fn set_active(handle: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let before = session.windows.lock().attention().active;
    if handle != 0
        && let Some(handle) = window(session, handle)
    {
        activation::activate(session, handle, false);
    }
    before.into()
}

pub(super) fn set_foreground(handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    match window(session, handle) {
        Some(handle) => {
            let (top, thread, is_free) = {
                let windows = session.windows.lock();
                let top = windows.top_level(handle);
                let holder = windows.get(windows.foreground);
                let is_free = holder.is_none_or(|window| window.process == process_id());
                (top, windows.get(top).map(|window| window.thread), is_free)
            };
            if is_free {
                session.set_foreground(top);
            }
            if thread == Some(current_thread_id()) {
                activation::activate(session, top, false);
            } else if let Some(owner) = thread.and_then(|thread| session.threads.get(thread)) {
                owner.queue.post_task(Task::Focused(top));
            }
            true
        }
        None => false,
    }
}

pub(super) fn foreground() -> u64 {
    session().map_or(0, |session| {
        let windows = session.windows.lock();
        if windows.foreground == 0 && session.display.is_headless() {
            return windows.attention().active.into();
        }
        windows.shown_foreground().into()
    })
}

pub(super) fn set_focus(handle: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let handle = match handle {
        0 => 0,
        handle => match window(session, handle) {
            Some(handle) => handle,
            None => return 0,
        },
    };
    activation::focus(session, handle).into()
}

pub(super) fn set_capture(handle: u64) -> u64 {
    session().map_or(0, |session| {
        activation::set_capture(session, handle as u32).into()
    })
}

pub(super) fn release_capture() -> bool {
    set_capture(0);
    true
}

pub(super) fn thread_state(state: u32) -> u64 {
    const FOCUS: u32 = 0;
    const ACTIVE: u32 = 1;
    const CAPTURE: u32 = 2;
    const DEFAULT_IME: u32 = 3;
    const DEFAULT_CONTEXT: u32 = 4;
    const INPUT_STATE: u32 = 5;
    const CURSOR: u32 = 6;
    const EXTRA: u32 = 7;
    const SENT_BY: u32 = 8;
    const MESSAGE_TIME: u32 = 9;
    const IS_GUI: u32 = 14;
    const SENDER: u32 = 16;
    let Some(session) = session() else {
        return 0;
    };
    match state {
        FOCUS => session.windows.lock().attention().focus.into(),
        ACTIVE => session.windows.lock().attention().active.into(),
        CAPTURE => session.windows.lock().attention().capture.into(),
        CURSOR => session.cursors.selected().into(),
        DEFAULT_IME => session.writers.default_window(current_thread_id()).into(),
        DEFAULT_CONTEXT => session.writers.default_context(current_thread_id()).into(),
        INPUT_STATE => u64::from(super::messages::has_input(session)),
        MESSAGE_TIME => crate::threads::current(session).map_or(0, |thread| {
            let time = thread.last_time.load(std::sync::atomic::Ordering::Relaxed);
            i64::from(time as i32) as u64
        }),
        IS_GUI => 1,
        EXTRA => crate::threads::current(session).map_or(0, |thread| {
            thread.extra.load(std::sync::atomic::Ordering::Relaxed)
        }),
        SENT_BY => crate::messages::incoming(session).0.into(),
        SENDER => crate::messages::incoming(session).1.into(),
        state => {
            tracing::debug!(state, "unknown thread state");
            0
        }
    }
}

pub(super) fn query(handle: u64, what: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let windows = session.windows.lock();
    let Some(found) = windows.get(handle as u32) else {
        return 0;
    };
    match what {
        0 if let Some((process, _)) = found.stands_for => process.into(),
        2 if let Some((_, thread)) = found.stands_for => thread.into(),
        0 | 1 => {
            let owner = session.threads.get(found.thread);
            owner.map_or(DESKTOP_PROCESS, |owner| owner.process).into()
        }
        2 => found.thread.into(),
        3 => windows.attentions.of(found.thread).active.into(),
        4 => windows.attentions.of(found.thread).focus.into(),
        7 => (windows.foreground != 0).into(),
        8 => session.writers.default_window(found.thread).into(),
        9 => session.writers.default_context(found.thread).into(),
        5 => 0,
        what => {
            tracing::debug!(what, "unknown window query");
            0
        }
    }
}

pub(super) fn control_console(what: u32, from: User<u8>, len: u32) -> Reply {
    const SET_WINDOW_OWNER: u32 = 6;
    const OWNER_LEN: u32 = 0x10;
    if what > SET_WINDOW_OWNER {
        return Err(NtStatus::UNSUCCESSFUL);
    }
    if what == SET_WINDOW_OWNER && len == OWNER_LEN {
        let handle = from.cast::<u64>().read()?;
        let [process, thread] = from.byte_offset(8).cast::<[u32; 2]>().read()?;
        let session = session().ok_or(NtStatus::UNSUCCESSFUL)?;
        let mut windows = session.windows.lock();
        let window = windows.get_mut(handle as u32);
        window.ok_or(NtStatus::INVALID_HANDLE)?.stands_for = Some((process, thread));
    }
    Ok(NtStatus::SUCCESS)
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(super) struct ThreadInformation {
    len: u32,
    flags: u32,
    active: u64,
    focus: u64,
    capture: u64,
    menu_owner: u64,
    move_size: u64,
    caret: u64,
    caret_rect: Rect,
}

unsafe impl Plain for ThreadInformation {}

pub(super) fn thread_information(thread: u32, to: User<ThreadInformation>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let (active, focus, capture) = {
        let windows = session.windows.lock();
        let attention = match thread {
            0 => windows.attention_around(windows.foreground),
            thread => windows.attentions.of(thread),
        };
        (attention.active, attention.focus, attention.capture)
    };
    let (caret, caret_rect) = session.caret.lock().place();
    let information = ThreadInformation {
        len: size_of::<ThreadInformation>() as u32,
        active: active.into(),
        focus: focus.into(),
        capture: capture.into(),
        caret: caret.into(),
        caret_rect,
        ..ThreadInformation::default()
    };
    to.write(information).is_ok()
}

pub(super) fn text(handle: u64, to: User<u16>, capacity: i32) -> i32 {
    let Some(session) = session() else {
        return 0;
    };
    let title = session
        .windows
        .lock()
        .get(handle as u32)
        .map(|window| window.title.clone());
    title
        .and_then(|title| {
            write_terminated(to.address(), capacity.max(0) as usize, &title, false).ok()
        })
        .map_or(0, |written| written as i32)
}

pub(super) fn set_text(handle: u64, text: User<LargeString>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let title = match text.given().map(|text| text.read()) {
        Some(Ok(text)) => text.text().unwrap_or_default(),
        Some(Err(_)) => return false,
        None => String::new(),
    };
    crate::default::set_title(session, handle, title);
    true
}

fn property_atom(name: u64, adds: bool) -> Option<u16> {
    if name < 0x1_0000 {
        return Some(name as u16);
    }
    match read_name(User::new(name)).ok()? {
        NameOrAtom::Atom(atom) => Some(atom),
        NameOrAtom::Name(name) if adds => add_global_atom(&name).ok(),
        NameOrAtom::Name(name) => find_global_atom(&name),
    }
}

pub(super) fn set_property(handle: u64, name: u64, value: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let (Some(handle), Some(atom)) = (window(session, handle), property_atom(name, true)) else {
        return false;
    };
    if let Some(window) = session.windows.lock().get_mut(handle) {
        window.properties.insert(atom, value);
    }
    true
}

pub(super) fn property(handle: u64, name: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(atom) = property_atom(name, false) else {
        return 0;
    };
    let windows = session.windows.lock();
    windows
        .get(handle as u32)
        .and_then(|window| window.properties.get(&atom).copied())
        .unwrap_or_default()
}

pub(super) fn remove_property(handle: u64, atom: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let mut windows = session.windows.lock();
    windows
        .get_mut(handle as u32)
        .and_then(|window| window.properties.remove(&(atom as u16)))
        .unwrap_or_default()
}

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(super) struct Placement {
    len: u32,
    flags: u32,
    how: u32,
    minimized: Point,
    maximized: Point,
    normal: Rect,
}

unsafe impl Plain for Placement {}

pub(super) fn placement(handle: u64, to: User<Placement>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let windows = session.windows.lock();
    let Some(window) = windows.get(handle) else {
        return false;
    };
    let how = if window.style & STYLE_MINIMIZED != 0 {
        position::SHOW_MINIMIZED
    } else if window.style & STYLE_MAXIMIZED != 0 {
        position::SHOW_MAXIMIZED
    } else {
        position::SHOW_NORMAL
    };
    let unset = Point { x: -1, y: -1 };
    let corner = if window.style & STYLE_CHILD != 0 {
        windows.get(window.parent).map(|parent| Point {
            x: -parent.client.left,
            y: -parent.client.top,
        })
    } else {
        None
    };
    let placement = Placement {
        len: size_of::<Placement>() as u32,
        flags: if window.returns_to_maximized {
            RESTORES_TO_MAXIMIZED
        } else {
            0
        },
        how,
        minimized: unset,
        maximized: unset,
        normal: window.normal.offset(corner.unwrap_or_default()),
    };
    to.write(placement).is_ok()
}

const RESTORES_TO_MAXIMIZED: u32 = 2;

pub(super) fn set_placement(handle: u64, from: User<Placement>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let (Some(handle), Ok(placement)) = (window(session, handle), from.read()) else {
        return false;
    };
    let normal = placement.normal;
    let is_arranged = {
        let mut windows = session.windows.lock();
        let origin = windows
            .get(handle)
            .filter(|window| window.style & STYLE_CHILD != 0)
            .and_then(|window| windows.get(window.parent))
            .map(|parent| parent.client.origin());
        let Some(window) = windows.get_mut(handle) else {
            return false;
        };
        window.returns_to_maximized = placement.flags & RESTORES_TO_MAXIMIZED != 0;
        let is_arranged = position::arrangement_of(window) != Arrangement::Normal;
        if is_arranged {
            window.normal = normal.offset(origin.unwrap_or_default());
        }
        is_arranged
    };
    if !is_arranged {
        let wanted = WindowPosition {
            x: normal.left,
            y: normal.top,
            width: normal.width(),
            height: normal.height(),
            flags: position::NO_ORDER | position::NO_ACTIVATE,
            ..WindowPosition::default()
        };
        position::set(session, handle, wanted, None);
    }
    position::show(session, handle, placement.how);
    true
}

pub(super) fn redraw_frame(handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let unmoved = WindowPosition {
        flags: position::NO_MOVE
            | position::NO_SIZE
            | position::NO_ORDER
            | position::NO_ACTIVATE
            | position::FRAME_CHANGED,
        ..WindowPosition::default()
    };
    position::set(session, handle, unmoved, None);
    true
}

pub(super) fn enumerate_monitors(dc: u64, area: User<Rect>, routine: u64, data: u64) -> bool {
    const CLIENT_MONITOR: u32 = 87;
    let Some(session) = session() else {
        return false;
    };
    let screen = session.screen();
    let shown = match area.given().map(|area| area.read()) {
        Some(Ok(area)) => area.intersection(&screen),
        Some(Err(_)) => return false,
        None => screen,
    };
    if shown.is_empty() {
        return true;
    }
    let mut arguments = Vec::new();
    arguments.extend(u64::from(session.monitor()).to_le_bytes());
    arguments.extend(dc.to_le_bytes());
    arguments.extend(crate::messages::bytes_of(&shown));
    arguments.extend(data.to_le_bytes());
    arguments.extend(routine.to_le_bytes());
    call_user(CLIENT_MONITOR, arguments.len(), |_| arguments).is_ok()
}

pub(super) fn monitor_name(_monitor: u64, to: User<u16>) -> bool {
    write_terminated(to.address(), 32, "\\\\.\\DISPLAY1", false).is_ok()
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct CompositionAttribute {
    attribute: u32,
    _padding: u32,
    data: u64,
    len: u64,
}

unsafe impl Plain for CompositionAttribute {}

pub(super) fn composition_attribute(handle: u64, asked: User<CompositionAttribute>) -> bool {
    use crate::composed::{attribute, value};
    let Ok(asked) = asked.read() else {
        return false;
    };
    let area = match asked.attribute {
        attribute::FRAME_BOUNDS => Some(shown_bounds(handle)),
        attribute::CAPTION_BUTTON_BOUNDS => Some(caption_bounds(handle)),
        _ => None,
    };
    if let Some(area) = area {
        return asked.len as usize >= size_of::<Rect>()
            && area.is_some_and(|area| User::new(asked.data).write(area).is_ok());
    }
    let answer = match asked.attribute {
        attribute::FRAME_IS_COMPOSED => Some(u32::from(is_top_level(handle))),
        attribute::CLOAKED => value(handle, attribute::CLOAK),
        attribute => value(handle, attribute),
    };
    asked.len as usize >= size_of::<u32>()
        && answer.is_some_and(|answer| User::new(asked.data).write(answer).is_ok())
}

pub(super) fn set_composition_attribute(handle: u64, wanted: User<CompositionAttribute>) -> bool {
    const ERROR_INVALID_WINDOW_HANDLE: u32 = 1400;
    let Ok(wanted) = wanted.read() else {
        return false;
    };
    let is_set = crate::composed::set(handle, wanted.attribute, wanted.data, wanted.len);
    if !is_set {
        set_last_error(ERROR_INVALID_WINDOW_HANDLE);
    }
    is_set
}

fn caption_bounds(handle: u64) -> Option<Rect> {
    let session = session()?;
    let windows = session.windows.lock();
    let window = windows.get(windows.resolve(handle as u32)?)?;
    Some(crate::frame::caption_buttons(window))
}

fn shown_bounds(handle: u64) -> Option<Rect> {
    let session = session()?;
    let windows = session.windows.lock();
    let window = windows.get(windows.resolve(handle as u32)?)?;
    let mut shown = crate::frame::shown_part(window);
    if crate::frame::is_framed(window) {
        shown.top -= crate::frame::caption_height(window.dots);
    }
    Some(shown.offset(window.rect.origin()))
}

pub(super) fn is_top_level(handle: u64) -> bool {
    session().is_some_and(|session| {
        session
            .windows
            .lock()
            .get(handle as u32)
            .is_some_and(|window| window.parent == session.root())
    })
}

pub(super) fn attach_input(one: u32, other: u32, is_attached: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    const ERROR_INVALID_PARAMETER: u32 = 87;
    let are_known = [one, other]
        .into_iter()
        .all(|thread| session.threads.get(thread).is_some());
    if one == other || !are_known {
        set_last_error(ERROR_INVALID_PARAMETER);
        return false;
    }
    let attentions = &mut session.windows.lock().attentions;
    if is_attached {
        attentions.attach(one, other);
        return true;
    }
    let is_detached = attentions.detach(one, other);
    if !is_detached {
        set_last_error(ERROR_INVALID_PARAMETER);
    }
    is_detached
}

pub(super) fn enabled_popup(handle: u64) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let windows = session.windows.lock();
    let is_popup = |top: &u32| {
        windows.get(*top).is_some_and(|window| {
            window.owner == handle
                && window.style & (STYLE_VISIBLE | STYLE_DISABLED) == STYLE_VISIBLE
        })
    };
    let popup = windows.top_levels().into_iter().find(is_popup);
    let found = popup.and_then(|popup| windows.get(popup));
    found.map_or(0, |window| window.at as u64)
}

pub(super) fn arrangement() -> u32 {
    session().map_or(0, |session| {
        session
            .arrangements
            .load(std::sync::atomic::Ordering::Relaxed)
    })
}
