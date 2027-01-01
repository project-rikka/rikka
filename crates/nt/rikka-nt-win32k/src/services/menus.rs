use rikka_nt_abi::{Plain, UnicodeString};
use rikka_nt_kernel::subsystem::{User, set_last_error};
use rikka_nt_measures::key::HELD;

use super::{session, window};
use crate::accelerators::{Accelerator, Modifiers, Stroke};
use crate::create;
use crate::geometry::{Point, Rect};
use crate::handles::HandleKind;
use crate::keyboard::{VK_CONTROL, VK_MENU, VK_SHIFT};
use crate::menus::{
    self, Item, Mark, Popup, Position, STATE_DEFAULT, TYPE_OWNER_DRAWN, TYPE_SEPARATOR,
};
use crate::messages::{Message, WM_CHAR, WM_KEYDOWN, WM_SYSCHAR, WM_SYSKEYDOWN, send};
use crate::position::{
    self, FRAME_CHANGED, NO_ACTIVATE, NO_MOVE, NO_ORDER, NO_SIZE, WindowPosition,
};
use crate::session::Session;
use crate::text::{NameOrAtom, read_name};
use crate::threads;
use crate::windows::EXTENDED_MDI_CHILD;

const ERROR_INVALID_MENU_HANDLE: u32 = 1401;
const BY_POSITION: u32 = 0x0400;
const NOT_FOUND: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct ItemInformation {
    len: u32,
    mask: u32,
    kind: u32,
    state: u32,
    identifier: u32,
    padding: u32,
    submenu: u64,
    checked: u64,
    unchecked: u64,
    data: u64,
    text: u64,
    text_len: u32,
    end: u32,
    bitmap: u64,
}

unsafe impl Plain for ItemInformation {}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct MenuInformation {
    len: u32,
    mask: u32,
    style: u32,
    highest: u32,
    background: u64,
    help: u32,
    padding: u32,
    data: u64,
}

unsafe impl Plain for MenuInformation {}

fn create_kind(is_popup: bool) -> u64 {
    session().map_or(0, |session| {
        session
            .windows
            .lock()
            .create_menu(&session.shared, &session.desktop, is_popup)
            .map_or(0, u64::from)
    })
}

pub(super) fn create() -> u64 {
    create_kind(false)
}

pub(super) fn create_popup() -> u64 {
    create_kind(true)
}

pub(super) fn destroy(menu: u64) -> bool {
    session().is_some_and(|session| {
        session
            .windows
            .lock()
            .destroy_menu(&session.shared, menu as u32)
    })
}

fn change<R>(
    session: &Session,
    menu: u32,
    change: impl FnOnce(&mut crate::menus::Menu) -> R,
) -> Option<R> {
    let mut windows = session.windows.lock();
    let Some(found) = windows.menus.get_mut(menu) else {
        set_last_error(ERROR_INVALID_MENU_HANDLE);
        return None;
    };
    let answer = change(found);
    windows.publish_menu(&session.desktop, menu);
    Some(answer)
}

fn apply(item: &mut Item, given: &ItemInformation, text: Option<String>) {
    const STATE: u32 = 0x0001;
    const IDENTIFIER: u32 = 0x0002;
    const SUBMENU: u32 = 0x0004;
    const CHECK_MARKS: u32 = 0x0008;
    const KIND: u32 = 0x0010;
    const DATA: u32 = 0x0020;
    const TEXT: u32 = 0x0040;
    const BITMAP: u32 = 0x0080;
    const FLAGS: u32 = 0x0100;
    const IS_BITMAP: u32 = 0x0004;
    let has = |bit: u32| given.mask & bit != 0;
    if has(STATE) {
        item.state = given.state;
    }
    if has(IDENTIFIER) {
        item.identifier = given.identifier;
    }
    if has(SUBMENU) {
        item.submenu = given.submenu as u32;
    }
    if has(CHECK_MARKS) {
        item.checked = given.checked;
        item.unchecked = given.unchecked;
    }
    if has(KIND | FLAGS) {
        item.kind = given.kind & !IS_BITMAP;
    }
    if has(DATA) {
        item.data = given.data;
    }
    if has(KIND) && given.kind & IS_BITMAP != 0 {
        item.bitmap = given.text;
    }
    if has(BITMAP) {
        item.bitmap = given.bitmap;
    }
    let is_text = given.kind & (IS_BITMAP | TYPE_OWNER_DRAWN | TYPE_SEPARATOR) == 0;
    if has(TEXT) || has(KIND) && is_text {
        item.text = text;
    }
    item.separate_if_empty();
}

pub(super) fn set_item(
    menu: u64,
    position: u32,
    is_index: bool,
    inserts: bool,
    given: User<ItemInformation>,
    text: User<UnicodeString>,
) -> bool {
    let (Some(session), Ok(given)) = (session(), given.read()) else {
        return false;
    };
    let text = text.given().and_then(|text| match read_name(text).ok()? {
        NameOrAtom::Name(text) => Some(text),
        NameOrAtom::Atom(_) => None,
    });
    let menu = menu as u32;
    let found = session
        .windows
        .lock()
        .menus
        .find(menu, Position::new(position, is_index));
    let (menu, index) = match (found, inserts) {
        (Some(found), _) => found,
        (None, true) => (menu, usize::MAX),
        (None, false) => return false,
    };
    change(session, menu, |menu| {
        if inserts {
            let index = index.min(menu.items.len());
            menu.items.insert(index, Item::default());
            apply(&mut menu.items[index], &given, text);
        } else {
            apply(&mut menu.items[index], &given, text);
        }
    })
    .is_some()
}

pub(super) fn set_information(menu: u64, given: User<MenuInformation>) -> bool {
    const HIGHEST: u32 = 0x01;
    const BACKGROUND: u32 = 0x02;
    const HELP: u32 = 0x04;
    const DATA: u32 = 0x08;
    const STYLE: u32 = 0x10;
    let (Some(session), Ok(given)) = (session(), given.read()) else {
        return false;
    };
    let has = |bit: u32| given.mask & bit != 0;
    change(session, menu as u32, |menu| {
        if has(HIGHEST) {
            menu.highest = given.highest;
        }
        if has(BACKGROUND) {
            menu.background = given.background;
        }
        if has(HELP) {
            menu.help = given.help;
        }
        if has(DATA) {
            menu.data = given.data;
        }
        if has(STYLE) {
            menu.style = given.style;
        }
    })
    .is_some()
}

fn take_item(menu: u64, position: u32, flags: u32) -> Option<Item> {
    let session = session()?;
    let place = Position::new(position, flags & BY_POSITION != 0);
    let (menu, index) = session.windows.lock().menus.find(menu as u32, place)?;
    change(session, menu, |menu| menu.items.remove(index))
}

pub(super) fn remove_item(menu: u64, position: u32, flags: u32) -> bool {
    take_item(menu, position, flags).is_some()
}

pub(super) fn delete_item(menu: u64, position: u32, flags: u32) -> bool {
    let Some(item) = take_item(menu, position, flags) else {
        return false;
    };
    if item.submenu != 0 {
        destroy(item.submenu.into());
    }
    true
}

fn change_state(menu: u64, position: u32, flags: u32, mask: u32) -> u32 {
    let Some(session) = session() else {
        return NOT_FOUND;
    };
    let place = Position::new(position, flags & BY_POSITION != 0);
    let found = session.windows.lock().menus.find(menu as u32, place);
    let Some((menu, index)) = found else {
        return NOT_FOUND;
    };
    change(session, menu, |menu| {
        let state = &mut menu.items[index].state;
        let before = *state & mask;
        *state = *state & !mask | flags & mask;
        before
    })
    .unwrap_or(NOT_FOUND)
}

pub(super) fn enable_item(menu: u64, position: u32, flags: u32) -> u32 {
    const GRAYED_AND_DISABLED: u32 = 0x3;
    change_state(menu, position, flags, GRAYED_AND_DISABLED)
}

pub(super) fn check_item(menu: u64, position: u32, flags: u32) -> u32 {
    const CHECKED: u32 = 0x8;
    change_state(menu, position, flags, CHECKED)
}

pub(super) fn set_default(menu: u64, position: u32, is_index: u32) -> bool {
    const DEFAULT: u32 = 0x1000;
    let Some(session) = session() else {
        return false;
    };
    let place = Position::new(position, is_index != 0);
    let found = session.windows.lock().menus.find(menu as u32, place);
    change(session, menu as u32, |menu| {
        for (index, item) in menu.items.iter_mut().enumerate() {
            item.state &= !DEFAULT;
            if found.is_some_and(|(_, wanted)| wanted == index) {
                item.state |= DEFAULT;
            }
        }
    })
    .is_some()
}

pub(super) fn refresh_frame(session: &Session, handle: u32) {
    let wanted = WindowPosition {
        flags: NO_SIZE | NO_MOVE | NO_ORDER | NO_ACTIVATE | FRAME_CHANGED,
        ..WindowPosition::default()
    };
    position::set(session, handle, wanted, None);
}

pub(super) fn set(handle: u64, menu: u64, _redraws: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    if let Some(window) = session.windows.lock().get_mut(handle) {
        window.identifier = menu;
    }
    refresh_frame(session, handle);
    true
}

pub(super) fn draw_bar(handle: u64) -> bool {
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

pub(super) fn system(handle: u64, resets: bool) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    if resets {
        let mut windows = session.windows.lock();
        let present = match windows.get_mut(handle) {
            Some(window) => std::mem::take(&mut window.system_menu),
            None => 0,
        };
        if present != 0 {
            windows.destroy_menu(&session.shared, present);
            windows.publish(&session.desktop, handle);
        }
        return 0;
    }
    let present = {
        let windows = session.windows.lock();
        windows.get(handle).map_or(0, |window| window.system_menu)
    };
    let bar = match present {
        0 => load_system(session, handle),
        bar => bar,
    };
    let windows = session.windows.lock();
    let popup = windows.menus.get(bar).and_then(|bar| bar.items.first());
    popup.map_or(0, |popup| popup.submenu.into())
}

fn load_system(session: &Session, handle: u32) -> u32 {
    const NORMAL: u64 = 16;
    const INSIDE: u64 = 32;
    const DIALOG: u64 = 48;
    const COMMANDS: [(u32, Mark); 4] = [
        (0xf020, Mark::Minimize),
        (0xf030, Mark::Maximize),
        (0xf060, Mark::Close),
        (0xf120, Mark::Restore),
    ];
    let kind = {
        let windows = session.windows.lock();
        match windows.get(handle) {
            Some(window) if window.extended_style & EXTENDED_MDI_CHILD != 0 => INSIDE,
            Some(window) if window.is_dialog => DIALOG,
            _ => NORMAL,
        }
    };
    let bar = create::load_menu(0, kind) as u32;
    let mut windows = session.windows.lock();
    let popup = { windows.menus.get(bar) }
        .and_then(|bar| bar.items.first())
        .map_or(0, |item| item.submenu);
    if let Some(popup) = windows.menus.get_mut(popup) {
        for item in &mut popup.items {
            let known = COMMANDS.iter().find(|known| known.0 == item.identifier);
            if let Some((_, mark)) = known {
                item.bitmap = mark.number();
            }
            if known.is_some_and(|known| known.1 == Mark::Close) {
                item.state |= STATE_DEFAULT;
            }
        }
    }
    windows.publish_menu(&session.desktop, popup);
    if let Some(window) = windows.get_mut(handle) {
        window.system_menu = bar;
    }
    windows.publish(&session.desktop, handle);
    bar
}

pub(super) fn track(menu: u64, flags: u32, x: i32, y: i32, handle: u64, _exclusion: u64) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(owner) = window(session, handle) else {
        return 0;
    };
    let popup = Popup {
        menu: menu as u32,
        owner,
        at: Point { x, y },
        flags,
    };
    menus::track_popup(session, popup)
}

pub(super) fn end() -> bool {
    match session() {
        Some(session) => {
            menus::end(session);
            true
        }
        None => false,
    }
}

pub(super) fn item_rect(handle: u64, menu: u64, index: u32, to: User<Rect>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let is_bar = session
        .windows
        .lock()
        .get(handle as u32)
        .is_some_and(|window| window.identifier as u32 == menu as u32);
    if !is_bar {
        return false;
    }
    menus::item_on_screen(session, handle as u32, index as usize)
        .is_some_and(|rect| to.write(rect).is_ok())
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct BarInformation {
    len: u32,
    bar: Rect,
    padding: u32,
    menu: u64,
    window: u64,
    flags: u32,
    end: u32,
}

unsafe impl Plain for BarInformation {}

pub(super) fn bar_information(
    handle: u64,
    object: i32,
    index: i32,
    to: User<BarInformation>,
) -> bool {
    const MENU_BAR: i32 = -3;
    let Some(session) = session() else {
        return false;
    };
    if object != MENU_BAR {
        return false;
    }
    let menu = {
        let windows = session.windows.lock();
        windows
            .get(handle as u32)
            .map_or(0, |window| window.identifier)
    };
    let rect = |index: i32| menus::item_on_screen(session, handle as u32, index as usize);
    let bar = match index {
        0 => {
            let first = rect(0).unwrap_or_default();
            let windows = session.windows.lock();
            windows.get(handle as u32).map_or(first, |window| {
                Rect::new(
                    window.client.left,
                    first.top,
                    window.client.right,
                    window.client.top,
                )
            })
        }
        index => rect(index - 1).unwrap_or_default(),
    };
    to.write(BarInformation {
        len: size_of::<BarInformation>() as u32,
        bar,
        padding: 0,
        menu,
        window: 0,
        flags: 0,
        end: 0,
    })
    .is_ok()
}

pub(super) fn create_accelerators(from: User<Accelerator>, count: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let read = (0..count as usize).map(|index| from.at(index).read());
    let Ok(table) = read.collect::<Result<Vec<_>, _>>() else {
        return 0;
    };
    let handle =
        session
            .windows
            .lock()
            .handles
            .insert(&session.shared, HandleKind::Accelerators, 0, 0, 0);
    let Some(handle) = handle else {
        return 0;
    };
    session.accelerators.lock().insert(handle, table);
    handle.into()
}

pub(super) fn destroy_accelerators(table: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let is_known = session
        .accelerators
        .lock()
        .remove(&(table as u32))
        .is_some();
    if is_known {
        session
            .windows
            .lock()
            .handles
            .remove(&session.shared, table as u32);
    }
    is_known
}

pub(super) fn copy_accelerators(table: u64, to: User<Accelerator>, count: u32) -> u32 {
    let table = session().and_then(|session| {
        let tables = session.accelerators.lock();
        tables.get(&(table as u32)).cloned()
    });
    let Some(table) = table else {
        return 0;
    };
    if to.is_null() {
        return table.len() as u32;
    }
    let part = &table[..table.len().min(count as usize)];
    if to.write_all(part).is_ok() {
        part.len() as u32
    } else {
        0
    }
}

pub(super) fn translate_accelerator(handle: u64, table: u64, message: User<Message>) -> bool {
    const WM_COMMAND: u32 = 0x0111;
    const FROM_ACCELERATOR: u64 = 1 << 16;
    let (Some(session), Ok(message)) = (session(), message.read()) else {
        return false;
    };
    let stroke = match message.number {
        WM_KEYDOWN | WM_SYSKEYDOWN => Stroke::Key(message.wide as u16),
        WM_CHAR | WM_SYSCHAR => Stroke::Letter(message.wide as u16),
        _ => return false,
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    let held = {
        let keys = thread.keys.lock();
        let is_held = |key: u8| keys[usize::from(key)] & HELD != 0;
        Modifiers {
            has_shift: is_held(VK_SHIFT),
            has_control: is_held(VK_CONTROL),
            has_alt: is_held(VK_MENU),
        }
    };
    let command = {
        let tables = session.accelerators.lock();
        tables.get(&(table as u32)).and_then(|table| {
            table
                .iter()
                .find(|entry| entry.matches(stroke, held))
                .map(|entry| entry.command)
        })
    };
    let (Some(command), Some(handle)) = (command, window(session, handle)) else {
        return false;
    };
    let wide = u64::from(command) | FROM_ACCELERATOR;
    send(session, handle, WM_COMMAND, wide, 0);
    true
}
