use rikka_nt_abi::{NtStatus, Plain, UnicodeString};
use rikka_nt_kernel::subsystem::{User, process_id, set_last_error};

use super::{session, window};
use crate::classes::{Class, ClassId, MenuName};
use crate::layout::class;
use crate::procedures::Procedure;
use crate::session::Session;
use crate::text::{NameOrAtom, fill, read_name, to_ansi};

const ERROR_CLASS_ALREADY_EXISTS: u32 = 1410;
const ERROR_CLASS_DOES_NOT_EXIST: u32 = 1411;
const ERROR_CLASS_HAS_WINDOWS: u32 = 1412;
const FLAG_IS_ANSI: u32 = 0x0002;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct ClassDescription {
    len: u32,
    style: u32,
    procedure: u64,
    class_extra: u32,
    window_extra: u32,
    instance: u64,
    icon: u64,
    cursor: u64,
    background: u64,
    menu: u64,
    name: u64,
    small_icon: u64,
}

unsafe impl Plain for ClassDescription {}
unsafe impl Plain for MenuName {}

pub(super) fn class_atom(session: &Session, name: &NameOrAtom, adds: bool) -> Option<u16> {
    match name {
        NameOrAtom::Atom(atom) => Some(*atom),
        NameOrAtom::Name(name) => {
            if let Some(number) = name.strip_prefix('#')
                && let Ok(atom) = number.parse()
            {
                return Some(atom);
            }
            let mut windows = session.windows.lock();
            if adds {
                Some(windows.atoms.add(name))
            } else {
                windows.atoms.find(name)
            }
        }
    }
}

fn found(session: &Session, name: User<UnicodeString>, instance: u64) -> Option<ClassId> {
    let atom = class_atom(session, &read_name(name).ok()?, false)?;
    session.windows.lock().classes.find(atom, instance)
}

pub(super) fn register(
    description: User<ClassDescription>,
    name: User<UnicodeString>,
    version: User<UnicodeString>,
    menu: User<MenuName>,
    function: u32,
    flags: u32,
    _wow: User<u32>,
) -> u16 {
    let Some(session) = session() else {
        return 0;
    };
    let read = || -> Result<_, NtStatus> {
        Ok((
            description.read()?,
            read_name(name)?,
            read_name(version)?,
            menu.read()?,
        ))
    };
    let Ok((description, name, version, menu)) = read() else {
        return 0;
    };
    let (Some(base_atom), Some(atom)) = (
        class_atom(session, &name, true),
        class_atom(session, &version, true),
    ) else {
        return 0;
    };
    let mut windows = session.windows.lock();
    let windows = &mut *windows;
    if windows.classes.is_registered(atom, description.instance) {
        set_last_error(ERROR_CLASS_ALREADY_EXISTS);
        return 0;
    }
    let procedure = Procedure {
        address: description.procedure,
        is_ansi: flags & FLAG_IS_ANSI != 0,
    };
    let behind = windows.procedures.behind(procedure.address);
    let procedure = behind.unwrap_or(procedure);
    let mut name = to_ansi(&windows.atoms.text(base_atom));
    name.push(0);
    let class = Class {
        atom,
        base_atom,
        name,
        process: process_id(),
        style: description.style,
        function: function as u16,
        is_ansi: procedure.is_ansi,
        procedure: procedure.address,
        class_extra: description.class_extra,
        window_extra: description.window_extra,
        instance: description.instance,
        icon: description.icon,
        small_icon: description.small_icon,
        cursor: description.cursor,
        background: description.background,
        menu,
        at: 0,
        windows: 0,
        context: 0,
    };
    match windows
        .classes
        .insert(&session.desktop, &mut windows.heap, class)
    {
        Some(_) => base_atom,
        None => 0,
    }
}

pub(super) fn unregister(name: User<UnicodeString>, instance: u64, menu: User<MenuName>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(id) = found(session, name, instance) else {
        set_last_error(ERROR_CLASS_DOES_NOT_EXIST);
        return false;
    };
    let mut windows = session.windows.lock();
    let windows = &mut *windows;
    let Some(class) = windows.classes.get(id) else {
        return false;
    };
    if class.windows > 0 {
        set_last_error(ERROR_CLASS_HAS_WINDOWS);
        return false;
    }
    let _ = menu.write(class.menu);
    let context = class.context;
    windows.classes.remove(&mut windows.heap, id);
    session.gdi.remove(context);
    true
}

pub(super) fn information(
    instance: u64,
    name: User<UnicodeString>,
    to: User<ClassDescription>,
    menu: User<u64>,
    is_ansi: bool,
) -> u16 {
    let Some(session) = session() else {
        return 0;
    };
    let id = found(session, name, instance);
    let windows = session.windows.lock();
    let Some(found) = id.and_then(|id| windows.classes.get(id)) else {
        set_last_error(ERROR_CLASS_DOES_NOT_EXIST);
        return 0;
    };
    let menu_name = if is_ansi {
        found.menu.ansi
    } else {
        found.menu.wide
    };
    let description = ClassDescription {
        len: size_of::<ClassDescription>() as u32,
        style: found.style & !class::GLOBAL_STYLE | found.style & class::GLOBAL_STYLE,
        procedure: found.procedure,
        class_extra: found.class_extra,
        window_extra: found.window_extra,
        instance: found.instance,
        icon: found.icon,
        cursor: found.cursor,
        background: found.background,
        menu: menu_name,
        name: 0,
        small_icon: found.small_icon,
    };
    if to.write(description).is_err() || !menu.is_null() && menu.write(menu_name).is_err() {
        return 0;
    }
    found.base_atom
}

pub(super) fn name(handle: u64, _is_real: bool, to: User<UnicodeString>) -> i32 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let name = {
        let windows = session.windows.lock();
        windows
            .get(handle)
            .and_then(|window| windows.classes.get(window.class))
            .map(|class| windows.atoms.text(class.base_atom))
    };
    name.and_then(|name| fill(to, &name).ok())
        .map_or(0, |written| written as i32)
}

pub(super) fn atom_name(atom: u16, to: User<UnicodeString>) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    let name = session.windows.lock().atoms.text(atom);
    fill(to, &name).map_or(0, |written| written as u32)
}

pub(super) fn register_message(name: User<UnicodeString>) -> u32 {
    let (Some(session), Ok(name)) = (session(), read_name(name)) else {
        return 0;
    };
    class_atom(session, &name, true).map_or(0, u32::from)
}

pub(super) fn picture(handle: u64, index: i32) -> u64 {
    const POINTER: i32 = -12;
    const ICON: i32 = -14;
    const SMALL_ICON: i32 = -34;
    let Some(session) = session() else {
        return 0;
    };
    let windows = session.windows.lock();
    let class = windows
        .get(handle as u32)
        .and_then(|window| windows.classes.get(window.class));
    class.map_or(0, |class| match index {
        POINTER => class.cursor,
        ICON => class.icon,
        SMALL_ICON => class.small_icon,
        _ => 0,
    })
}

fn exchange(session: &Session, handle: u32, index: i32, value: u64, is_ansi: bool) -> Option<u64> {
    const PROCEDURE: i32 = -24;
    let mut windows = session.windows.lock();
    let id = windows.get(handle)?.class;
    if index == PROCEDURE {
        let new = windows.procedures.behind(value).unwrap_or(Procedure {
            address: value,
            is_ansi,
        });
        let class = windows.classes.get_mut(id)?;
        let before = Procedure {
            address: std::mem::replace(&mut class.procedure, new.address),
            is_ansi: std::mem::replace(&mut class.is_ansi, new.is_ansi),
        };
        class.publish(&session.desktop);
        return Some(windows.told_procedure(&session.shared, &session.desktop, before, is_ansi));
    }
    let class = windows.classes.get_mut(id)?;
    if index >= 0 {
        let at = class.at + class::EXTRA + index as usize;
        if index as u32 + 8 > class.class_extra {
            return None;
        }
        let before = session.desktop.get::<u64>(at);
        session.desktop.put(at, value);
        return Some(before);
    }
    let before = match index {
        -8 => std::mem::replace(&mut class.menu.wide, value),
        -10 => std::mem::replace(&mut class.background, value),
        -12 => std::mem::replace(&mut class.cursor, value),
        -14 => std::mem::replace(&mut class.icon, value),
        -16 => std::mem::replace(&mut class.instance, value),
        -18 => std::mem::replace(&mut class.window_extra, value as u32).into(),
        -26 => std::mem::replace(&mut class.style, value as u32).into(),
        -34 => std::mem::replace(&mut class.small_icon, value),
        _ => return None,
    };
    class.publish(&session.desktop);
    Some(before)
}

pub(super) fn set_long(handle: u64, index: i32, value: u64, is_ansi: bool) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    window(session, handle)
        .and_then(|handle| exchange(session, handle, index, value, is_ansi))
        .unwrap_or_default()
}

pub(super) fn set_word(handle: u64, index: i32, value: u16) -> u16 {
    const ERROR_INVALID_INDEX: u32 = 1413;
    const WORD_LEN: u32 = 2;
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let windows = session.windows.lock();
    let class = windows
        .get(handle)
        .and_then(|window| windows.classes.get(window.class));
    let at = class
        .filter(|class| index >= 0 && index as u32 + WORD_LEN <= class.class_extra)
        .map(|class| class.at + class::EXTRA + index as usize);
    let Some(at) = at else {
        drop(windows);
        rikka_nt_kernel::subsystem::set_last_error(ERROR_INVALID_INDEX);
        return 0;
    };
    let before = session.desktop.get(at);
    session.desktop.put(at, value);
    before
}
