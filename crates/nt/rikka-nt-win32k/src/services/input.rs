use rikka_nt_abi::{Plain, UnicodeString};
use rikka_nt_kernel::subsystem::{User, set_last_error};
use rikka_nt_measures::key::{state_word, state_word_now};

use super::session;
use crate::cursors::{CursorData, Look, Wanted};
use crate::geometry::{Point, Rect};
use crate::input::{Button, text_action};
use crate::keyboard::{KeyStates, ScanCode, Typed};
use crate::low_level::{self, Action};
use crate::mouse::{self, Tracking};
use crate::session::Session;
use crate::text::{NameOrAtom, read_name, write_terminated};
use crate::threads;

pub(super) fn key_state(key: u32) -> i16 {
    session()
        .and_then(|session| threads::current(session).ok())
        .map_or(0, |thread| {
            state_word(thread.keys.lock()[key as u8 as usize])
        })
}

pub(super) fn key_state_now(key: u32) -> i16 {
    session().map_or(0, |session| {
        state_word_now(session.input.keys()[key as u8 as usize])
    })
}

pub(super) fn keyboard_state(to: User<u8>) -> bool {
    session()
        .and_then(|session| threads::current(session).ok())
        .is_some_and(|thread| to.write_all(&*thread.keys.lock()).is_ok())
}

pub(super) fn set_keyboard_state(from: User<KeyStates>) -> bool {
    let thread = session().and_then(|session| threads::current(session).ok());
    match (thread, from.read()) {
        (Some(thread), Ok(states)) => {
            *thread.keys.lock() = states;
            true
        }
        _ => false,
    }
}

pub(super) fn typed_units(session: &Session, key: u8) -> Vec<u16> {
    let (Some(layout), Ok(thread)) = (session.input.layout(), threads::current(session)) else {
        return Vec::new();
    };
    let states = *thread.keys.lock();
    let typed = layout.typed(key, &states);
    match typed {
        Typed::Nothing => Vec::new(),
        Typed::Dead(accent) => {
            *thread.accent.lock() = Some(accent);
            Vec::new()
        }
        Typed::Characters(units, count) => {
            let accent = thread.accent.lock().take();
            match accent {
                Some(accent) if count == 1 => match layout.composed(accent, units[0]) {
                    Some(both) => vec![both],
                    None => vec![accent, units[0]],
                },
                _ => units[..count].to_vec(),
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn to_unicode(
    key: u32,
    _scan: u32,
    states: User<KeyStates>,
    to: User<u16>,
    capacity: i32,
    _flags: u32,
    _layout: u64,
) -> i32 {
    const DEAD: i32 = -1;
    let Some(layout) = session().and_then(|session| session.input.layout()) else {
        return 0;
    };
    let Ok(states) = states.read() else {
        return 0;
    };
    let (units, answer) = match layout.typed(key as u8, &states) {
        Typed::Nothing => return 0,
        Typed::Dead(accent) => (vec![accent], DEAD),
        Typed::Characters(units, count) => (units[..count].to_vec(), count as i32),
    };
    let mut units = units;
    units.truncate(capacity.max(0) as usize);
    if (units.len() as i32) < capacity {
        units.push(0);
    }
    if to.write_all(&units).is_ok() {
        answer
    } else {
        0
    }
}

pub(super) fn map_key(code: u32, kind: u32, _layout: u64) -> u32 {
    const KEY_TO_SCAN: u32 = 0;
    const SCAN_TO_KEY: u32 = 1;
    const KEY_TO_LETTER: u32 = 2;
    const SCAN_TO_SIDED_KEY: u32 = 3;
    const KEY_TO_EXTENDED_SCAN: u32 = 4;
    let Some(layout) = session().and_then(|session| session.input.layout()) else {
        return 0;
    };
    let none: KeyStates = [0; 256];
    match kind {
        KEY_TO_SCAN => layout
            .scan_code(code as u8)
            .map_or(0, |scan| u32::from(scan.0 & 0xff)),
        KEY_TO_EXTENDED_SCAN => layout
            .scan_code(code as u8)
            .map_or(0, |scan| u32::from(scan.0)),
        SCAN_TO_KEY | SCAN_TO_SIDED_KEY => {
            let key = layout.virtual_key(ScanCode(code as u16), &none);
            match key {
                0xa0 | 0xa1 if kind == SCAN_TO_KEY => 0x10,
                0xa2 | 0xa3 if kind == SCAN_TO_KEY => 0x11,
                0xa4 | 0xa5 if kind == SCAN_TO_KEY => 0x12,
                key => key.into(),
            }
        }
        KEY_TO_LETTER => match layout.typed(code as u8, &none) {
            Typed::Characters([unit, _], _) => {
                let letter = char::from_u32(unit.into()).unwrap_or_default();
                letter.to_ascii_uppercase().into()
            }
            Typed::Dead(accent) => u32::from(accent) | 1 << 31,
            Typed::Nothing => 0,
        },
        _ => 0,
    }
}

pub(super) fn key_for_letter(unit: u16, _layout: u64, _is_extended: bool) -> i16 {
    const NONE: i16 = -1;
    session()
        .and_then(|session| session.input.layout()?.key_for(unit))
        .map_or(NONE, |key| key as i16)
}

pub(super) fn key_name(long: i32, to: User<u16>, capacity: i32) -> i32 {
    let extended = if long & 1 << 24 != 0 { 0xe000 } else { 0 };
    let scan = ScanCode(extended | (long >> 16) as u16 & 0xff);
    session()
        .and_then(|session| session.input.layout()?.key_name(scan))
        .and_then(|name| {
            write_terminated(to.address(), capacity.max(0) as usize, &name, false).ok()
        })
        .map_or(0, |written| written as i32)
}

pub(super) fn keyboard_layout(_thread: u32) -> u64 {
    session()
        .and_then(|session| session.input.layout())
        .map_or(0, |layout| i64::from(layout.identifier as i32) as u64)
}

pub(super) fn load_layout() -> u64 {
    keyboard_layout(0)
}

pub(super) fn keyboard_layouts(capacity: u32, to: User<u64>) -> u32 {
    if capacity > 0 && to.write(keyboard_layout(0)).is_err() {
        return 0;
    }
    1
}

pub(super) fn keyboard_layout_name(to: User<UnicodeString>) -> bool {
    let language = keyboard_layout(0) as u16;
    crate::text::fill(to, &format!("{language:08X}")).is_ok()
}

pub(super) fn keyboard_type(kind: u32) -> u32 {
    const JAPANESE: u16 = 0x0411;
    let is_japanese = keyboard_layout(0) as u16 == JAPANESE;
    match (kind, is_japanese) {
        (0, true) => 7,
        (0, false) => 4,
        (1, true) => 2,
        (1, false) => 0,
        (2, _) => 12,
        _ => 0,
    }
}

pub(super) fn pointer_position(to: User<Point>, _kind: u32) -> bool {
    session().is_some_and(|session| to.write(session.input.pointer()).is_ok())
}

pub(super) fn set_pointer_position(x: i32, y: i32) -> bool {
    match session() {
        Some(session) => {
            session.input.place_pointer(session, Point { x, y });
            true
        }
        None => false,
    }
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct PointerInformation {
    len: u32,
    flags: u32,
    cursor: u64,
    at: Point,
}

unsafe impl Plain for PointerInformation {}

pub(super) fn pointer_information(to: User<PointerInformation>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let information = PointerInformation {
        len: size_of::<PointerInformation>() as u32,
        flags: session.cursors.is_shown().into(),
        cursor: session.cursors.selected().into(),
        at: session.input.pointer(),
    };
    to.write(information).is_ok()
}

pub(super) fn set_cursor(cursor: u64) -> u64 {
    session().map_or(0, |session| {
        session.cursors.select(session, cursor as u32).into()
    })
}

pub(super) fn cursor() -> u64 {
    session().map_or(0, |session| session.cursors.selected().into())
}

pub(super) fn show_cursor(is_shown: bool) -> i32 {
    session().map_or(0, |session| session.cursors.show(session, is_shown))
}

pub(super) fn create_cursor(is_icon: bool) -> u64 {
    session().map_or(0, |session| session.cursors.create(session, is_icon).into())
}

pub(super) fn destroy_cursor(cursor: u64, _flags: u32) -> bool {
    session().is_some_and(|session| session.cursors.destroy(session, cursor as u32))
}

fn text_of(name: User<UnicodeString>) -> String {
    match read_name(name) {
        Ok(NameOrAtom::Name(name)) => name,
        _ => String::new(),
    }
}

pub(super) fn fill_cursor(
    cursor: u64,
    module: User<UnicodeString>,
    name: User<UnicodeString>,
    data: User<CursorData>,
    _flags: u32,
) -> bool {
    let (Some(session), Ok(data)) = (session(), data.read()) else {
        return false;
    };
    let name = read_name(name).ok();
    session
        .cursors
        .fill(cursor as u32, text_of(module), name, &data)
}

pub(super) fn find_cursor(
    module: User<UnicodeString>,
    name: User<UnicodeString>,
    wanted: User<Wanted>,
) -> u64 {
    let (Some(session), Ok(name), Ok(wanted)) = (session(), read_name(name), wanted.read()) else {
        return 0;
    };
    session
        .cursors
        .find(session, &text_of(module), &name, &wanted)
        .into()
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct IconInformation {
    is_icon: u32,
    hotspot: Point,
    padding: u32,
    mask: u64,
    color: u64,
}

unsafe impl Plain for IconInformation {}

fn copied(session: &Session, bitmap: u32) -> u64 {
    if bitmap == 0 {
        return 0;
    }
    session.gdi.duplicate_bitmap(bitmap).into()
}

pub(super) fn icon_information(
    cursor: u64,
    to: User<IconInformation>,
    module: User<UnicodeString>,
    name: User<UnicodeString>,
    bits: User<u32>,
    _is_internal: bool,
) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(found) = session.cursors.at_step(cursor as u32, 0) else {
        return false;
    };
    let information = IconInformation {
        is_icon: found.is_icon.into(),
        hotspot: found.hotspot,
        padding: 0,
        mask: copied(session, found.mask),
        color: copied(session, found.color),
    };
    if let Some(module) = module.given() {
        let _ = crate::text::fill(module, &found.module);
    }
    if let (Some(name), Some(NameOrAtom::Name(text))) = (name.given(), &found.name) {
        let _ = crate::text::fill(name, text);
    }
    if let Some(bits) = bits.given() {
        let _ = bits.write(32);
    }
    to.write(information).is_ok()
}

pub(super) fn icon_size(cursor: u64, step: u32, width: User<i32>, height: User<i32>) -> bool {
    let Some(found) = session().and_then(|session| session.cursors.at_step(cursor as u32, step))
    else {
        return false;
    };
    width.write(found.width).is_ok() && height.write(found.height * 2).is_ok()
}

pub(super) fn frame_information(cursor: u64, step: u32, rate: User<u32>, count: User<u32>) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(found) = session.cursors.get(cursor as u32) else {
        return 0;
    };
    let Some((frame, time)) = found.steps.get(step as usize) else {
        let _ = (rate.write(0), count.write(1));
        return cursor;
    };
    let _ = (rate.write(*time), count.write(found.steps.len() as u32));
    found
        .frames
        .get(*frame as usize)
        .map_or(0, |frame| u64::from(*frame))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_icon(
    dc: u32,
    x: i32,
    y: i32,
    icon: u64,
    width: i32,
    height: i32,
    step: u32,
    brush: u32,
    flags: u32,
    _is_meta: bool,
    _data: u64,
) -> bool {
    const MASK: u32 = 0x0001;
    const IMAGE: u32 = 0x0002;
    const DEFAULT_SIZE: u32 = 0x0008;
    const WHITE: u32 = 0xff_ffff;
    const STANDARD_SIZE: i32 = 32;
    let Some(session) = session() else {
        return false;
    };
    let Some(found) = session.cursors.at_step(icon as u32, step) else {
        return false;
    };
    let Some(picture) = Look::of(session, &found) else {
        return false;
    };
    let size = |asked: i32, own: i32| match asked {
        0 if flags & DEFAULT_SIZE != 0 => STANDARD_SIZE,
        0 => own,
        asked => asked,
    };
    let (width, height) = (size(width, found.width), size(height, found.height));
    let Some(canvas) = session.gdi.canvas(session, dc) else {
        return true;
    };
    let area = canvas.place(Rect::from_size(x, y, width, height));
    if brush != 0 {
        let fill = session.gdi.paint_of(&canvas, brush);
        canvas.fill(
            session,
            area,
            &fill,
            crate::gdi::RasterOperation::PATTERN_COPY,
        );
    }
    let own_size = (found.width, found.height);
    let (shows_mask, shows_image) = (flags & MASK != 0, flags & IMAGE != 0);
    match picture {
        _ if !shows_mask && !shows_image => {}
        Look::Blended(pixels) if shows_image => {
            canvas.compose(session, area, &pixels, own_size.0, own_size.1);
        }
        Look::Blended(pixels) => canvas.combine(session, area, own_size, |index, _| {
            if pixels[index] >> 24 == 0 { WHITE } else { 0 }
        }),
        Look::Masked { kept, changes } => {
            canvas.combine(session, area, own_size, |index, below| {
                match (shows_mask, shows_image) {
                    (true, true) => below & kept[index] ^ changes[index],
                    (true, false) => kept[index],
                    _ => changes[index],
                }
            });
        }
    }
    true
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct TrackRequest {
    len: u32,
    flags: u32,
    window: u64,
    hover_time: u32,
    padding: u32,
}

unsafe impl Plain for TrackRequest {}

pub(super) fn track_pointer(request: User<TrackRequest>) -> bool {
    const CANCEL: u32 = 1 << 31;
    const QUERY: u32 = 1 << 30;
    const USUAL_HOVER_TIME: u32 = 400;
    let (Some(session), Ok(request_data)) = (session(), request.read()) else {
        return false;
    };
    let Ok(thread) = threads::current(session) else {
        return false;
    };
    let window = request_data.window as u32;
    let mut tracked = thread.tracked.lock();
    if request_data.flags & QUERY != 0 {
        let found = tracked.first().copied();
        drop(tracked);
        let answer = TrackRequest {
            flags: found.map_or(0, |tracking| tracking.flags),
            window: found.map_or(0, |tracking| tracking.window.into()),
            ..request_data
        };
        return request.write(answer).is_ok();
    }
    let part = request_data.flags & mouse::TRACK_FRAME;
    let kinds = request_data.flags & (mouse::TRACK_HOVER | mouse::TRACK_LEAVE) | part;
    let present = tracked.iter().position(|tracking| {
        tracking.window == window && tracking.flags & mouse::TRACK_FRAME == part
    });
    if request_data.flags & CANCEL != 0 {
        if let Some(index) = present {
            tracked.remove(index);
            mouse::stop_waiting_for_rest(&thread, window);
        }
        return true;
    }
    let index = present.unwrap_or_else(|| {
        tracked.push(Tracking {
            window,
            flags: 0,
            rest: Point::default(),
            hover_time: 0,
        });
        tracked.len() - 1
    });
    let tracking = &mut tracked[index];
    tracking.flags |= kinds;
    if kinds & mouse::TRACK_HOVER != 0 {
        tracking.rest = session.input.pointer();
        tracking.hover_time = match request_data.hover_time {
            0 | u32::MAX => USUAL_HOVER_TIME,
            asked => asked,
        };
        mouse::wait_for_rest(&thread, tracking);
    }
    true
}

pub(super) fn double_click_time() -> u32 {
    500
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct InputRequest {
    kind: u32,
    padding: u32,
    words: [u32; 8],
}

unsafe impl Plain for InputRequest {}

pub(super) fn use_mouse(session: &Session, words: &[u32; 8]) {
    const MOVES: u32 = 0x0001;
    const BUTTONS: [(u32, Button); 3] = [
        (0x0002, Button::Left),
        (0x0008, Button::Right),
        (0x0020, Button::Middle),
    ];
    const EXTRA_BUTTON_DOWN: u32 = 0x0080;
    const EXTRA_BUTTON_UP: u32 = 0x0100;
    const WHEEL: u32 = 0x0800;
    const HORIZONTAL_WHEEL: u32 = 0x1000;
    const IS_ABSOLUTE: u32 = 0x8000;
    const FULL_RANGE: i64 = 0x1_0000;
    let [x, y, data, flags, ..] = *words;
    let (x, y) = (x as i32, y as i32);
    if flags & MOVES != 0 {
        let screen = session.screen();
        let before = session.input.pointer();
        let at = if flags & IS_ABSOLUTE != 0 {
            let place =
                |part: i32, len: i32| (i64::from(part) * i64::from(len) / FULL_RANGE) as i32;
            Point {
                x: screen.left + place(x, screen.width()),
                y: screen.top + place(y, screen.height()),
            }
        } else {
            Point {
                x: before.x + x,
                y: before.y + y,
            }
        };
        low_level::enter(session, Action::Motion { at }, true);
        session.input.place_pointer(session, at);
    }
    for (down, button) in BUTTONS {
        for (bit, is_pressed) in [(down, true), (down << 1, false)] {
            if flags & bit != 0 {
                low_level::enter(session, Action::Button { button, is_pressed }, true);
            }
        }
    }
    for (bit, is_pressed) in [(EXTRA_BUTTON_DOWN, true), (EXTRA_BUTTON_UP, false)] {
        if flags & bit != 0 {
            let button = if data & 1 != 0 {
                Button::Side
            } else {
                Button::Extra
            };
            low_level::enter(session, Action::Button { button, is_pressed }, true);
        }
    }
    for (bit, is_horizontal) in [(WHEEL, false), (HORIZONTAL_WHEEL, true)] {
        if flags & bit != 0 {
            let action = Action::Wheel {
                delta: (data as i32),
                is_horizontal,
            };
            low_level::enter(session, action, true);
        }
    }
}

pub(super) fn use_keyboard(session: &Session, codes: u32, flags: u32) {
    const IS_EXTENDED: u32 = 1;
    const IS_RELEASE: u32 = 2;
    const IS_TEXT: u32 = 4;
    const IS_SCAN_CODE: u32 = 8;
    let is_pressed = flags & IS_RELEASE == 0;
    if flags & IS_TEXT != 0 {
        let action = text_action((codes >> 16) as u16, is_pressed);
        low_level::enter(session, action, true);
        return;
    }
    let extended = if flags & IS_EXTENDED != 0 { 0xe000 } else { 0 };
    let scan = ScanCode((codes >> 16) as u16 & 0xff | extended);
    let layout = session.input.layout();
    let key = if flags & IS_SCAN_CODE != 0 {
        layout.map_or(0, |layout| layout.virtual_key(scan, &session.input.keys()))
    } else {
        codes as u8
    };
    low_level::enter(session, Action::key(key, scan, is_pressed), true);
}

pub(super) fn send_input(count: u32, requests: User<InputRequest>, len: u32) -> u32 {
    const MOUSE: u32 = 0;
    const KEYBOARD: u32 = 1;
    let Some(session) = session() else {
        return 0;
    };
    if len as usize != size_of::<InputRequest>() {
        return 0;
    }
    let mut done = 0;
    for index in 0..count as usize {
        let Ok(request) = requests.at(index).read() else {
            break;
        };
        match request.kind {
            MOUSE => use_mouse(session, &request.words),
            KEYBOARD => use_keyboard(session, request.words[0], request.words[1]),
            _ => {}
        }
        done += 1;
    }
    done
}

pub(super) fn hide_while_typing() -> bool {
    const HIDES_WHILE_TYPING: u32 = 0x1020;
    let Some(session) = session() else {
        return false;
    };
    if session.parameters.get(HIDES_WHILE_TYPING) != Some(0) {
        session.cursors.select(session, 0);
    }
    true
}

pub(super) fn set_standard(cursor: u64, number: u32) -> bool {
    const ERROR_INVALID_CURSOR_HANDLE: u32 = 1402;
    let is_done = session().is_some_and(|session| {
        session
            .cursors
            .replace_standard(session, number as u16, cursor as u32)
    });
    if !is_done {
        set_last_error(ERROR_INVALID_CURSOR_HANDLE);
    }
    is_done
}

pub(super) fn reload_standard() -> bool {
    if let Some(session) = session() {
        session.cursors.reload_standard(session);
    }
    true
}

pub(super) fn link_resolution(cursor: u64, other: u64, _dots: u32) -> bool {
    const ERROR_INVALID_PARAMETER: u32 = 87;
    let is_known = session().is_some_and(|session| {
        let mut both = [cursor, other].into_iter();
        both.all(|cursor| session.cursors.get(cursor as u32).is_some())
    });
    if !is_known {
        set_last_error(ERROR_INVALID_PARAMETER);
    }
    is_known
}

pub(super) fn forget_click() -> bool {
    let thread = session().and_then(|session| threads::current(session).ok());
    if let Some(thread) = thread {
        *thread.last_click.lock() = None;
    }
    true
}
