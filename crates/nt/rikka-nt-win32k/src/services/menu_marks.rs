use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::{User, set_last_error};

use super::menus::system;
use super::{session, window};
use crate::geometry::Point;
use crate::menus::{self, Position, STATE_SELECTED};
use crate::windows::{
    STYLE_MAXIMIZE_BOX, STYLE_MAXIMIZED, STYLE_MINIMIZE_BOX, STYLE_MINIMIZED, STYLE_SYSTEM_MENU,
    STYLE_THICK_FRAME,
};

const ERROR_INVALID_FLAGS: u32 = 1004;
const ERROR_INVALID_MENU_HANDLE: u32 = 1401;
const ERROR_NO_SYSTEM_MENU: u32 = 1437;

fn unknown_menu() -> bool {
    set_last_error(ERROR_INVALID_MENU_HANDLE);
    false
}

pub(super) fn highlight(handle: u64, menu: u64, item: u32, flags: u32) -> bool {
    const BY_INDEX: u32 = 0x400;
    const IS_HIGHLIGHTED: u32 = 0x80;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    if flags >> 16 != 0 {
        set_last_error(ERROR_INVALID_FLAGS);
        return false;
    }
    {
        let mut windows = session.windows.lock();
        let place = Position::new(item, flags & BY_INDEX != 0);
        let Some((menu, index)) = windows.menus.find(menu as u32, place) else {
            drop(windows);
            return unknown_menu();
        };
        if let Some(item) = windows
            .menus
            .get_mut(menu)
            .and_then(|menu| menu.items.get_mut(index))
        {
            item.state &= !STATE_SELECTED;
            item.state |= flags & IS_HIGHLIGHTED;
        }
        windows.publish_menu(&session.desktop, menu);
    }
    let selected = {
        let windows = session.windows.lock();
        let bar = windows.get(handle).map_or(0, |window| window.identifier);
        let menu = windows.menus.get(bar as u32);
        menu.and_then(|menu| {
            let mut items = menu.items.iter();
            items.position(|item| item.state & STATE_SELECTED != 0)
        })
    };
    menus::paint_bar(session, handle, selected);
    true
}

pub(super) fn item_at(handle: u64, menu: u64, at: u64) -> i32 {
    const NONE: i32 = -1;
    let point = Point {
        x: at as u32 as i32,
        y: (at >> 32) as u32 as i32,
    };
    let Some(session) = session() else {
        return NONE;
    };
    let count = {
        let windows = session.windows.lock();
        let Some(found) = windows.menus.get(menu as u32) else {
            drop(windows);
            unknown_menu();
            return NONE;
        };
        found.items.len()
    };
    let place = |index: usize| match window(session, handle) {
        Some(handle) => menus::item_on_screen(session, handle, index),
        None => None,
    };
    (0..count)
        .find(|index| place(*index).is_some_and(|area| area.contains(point)))
        .map_or(NONE, |index| index as i32)
}

pub(super) fn set_help(menu: u64, help: u32) -> bool {
    change(menu, |menu| menu.help = help)
}

pub(super) fn read_from_right(menu: u64) -> bool {
    const FROM_RIGHT: u32 = 1 << 4;
    change(menu, |menu| menu.style |= FROM_RIGHT)
}

fn change(menu: u64, change: impl FnOnce(&mut menus::Menu)) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let mut windows = session.windows.lock();
    match windows.menus.get_mut(menu as u32) {
        Some(found) => {
            change(found);
            windows.publish_menu(&session.desktop, menu as u32);
            true
        }
        None => {
            drop(windows);
            unknown_menu()
        }
    }
}

pub(super) fn system_place(handle: u64) -> u64 {
    let menu = system(handle, false);
    session().map_or(0, |session| {
        let windows = session.windows.lock();
        let menu = windows.menus.get(menu as u32);
        menu.map_or(0, |menu| menu.at as u64)
    })
}

pub(super) fn set_system(handle: u64, menu: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    if windows.menus.get(menu as u32).is_none() {
        drop(windows);
        return unknown_menu();
    }
    let Some(found) = windows
        .get_mut(handle)
        .filter(|window| window.style & STYLE_SYSTEM_MENU != 0)
    else {
        drop(windows);
        set_last_error(ERROR_NO_SYSTEM_MENU);
        return false;
    };
    let before = std::mem::replace(&mut found.system_menu, menu as u32);
    if before != 0 && before != menu as u32 {
        windows.destroy_menu(&session.shared, before);
    }
    true
}

pub(super) fn update_system(handle: u64) -> bool {
    const SIZE: u32 = 0xf000;
    const MOVE: u32 = 0xf010;
    const MINIMIZE: u32 = 0xf020;
    const MAXIMIZE: u32 = 0xf030;
    const RESTORE: u32 = 0xf120;
    const GRAYED: u32 = 3;
    let menu = system(handle, false) as u32;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let mut windows = session.windows.lock();
    let Some(style) = windows.get(handle).map(|window| window.style) else {
        return false;
    };
    let (is_minimized, is_maximized) = (style & STYLE_MINIMIZED != 0, style & STYLE_MAXIMIZED != 0);
    let can_do = |command: u32| match command {
        SIZE => style & STYLE_THICK_FRAME != 0 && !is_minimized && !is_maximized,
        MOVE => !is_maximized,
        MINIMIZE => style & STYLE_MINIMIZE_BOX != 0 && !is_minimized,
        MAXIMIZE => style & STYLE_MAXIMIZE_BOX != 0 && !is_maximized,
        RESTORE => is_minimized || is_maximized,
        _ => true,
    };
    if let Some(menu) = windows.menus.get_mut(menu) {
        for item in &mut menu.items {
            if matches!(item.identifier, SIZE | MOVE | MINIMIZE | MAXIMIZE | RESTORE) {
                item.state &= !GRAYED;
                item.state |= if can_do(item.identifier) { 0 } else { GRAYED };
            }
        }
    }
    windows.publish_menu(&session.desktop, menu);
    true
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct DragTarget {
    gap: u32,
    padding: u32,
    menu: u64,
    index: u32,
    more_padding: u32,
    owner: u64,
}

unsafe impl Plain for DragTarget {}

pub(super) fn drag_over(at: User<Point>, to: User<DragTarget>) -> bool {
    const GAP: i32 = 4;
    const ABOVE: u32 = 1;
    const BELOW: u32 = 2;
    let (Some(session), Ok(point)) = (session(), at.read()) else {
        return false;
    };
    let Some(entry) = menus::open_entry_at(session, point) else {
        return false;
    };
    let gap = if point.y < entry.area.top + GAP {
        ABOVE
    } else if point.y >= entry.area.bottom - GAP {
        BELOW
    } else {
        0
    };
    let target = DragTarget {
        gap,
        padding: 0,
        menu: entry.menu.into(),
        index: entry.index as u32,
        more_padding: 0,
        owner: entry.owner.into(),
    };
    to.write(target).is_ok()
}

pub(super) fn drag_left() -> bool {
    true
}
