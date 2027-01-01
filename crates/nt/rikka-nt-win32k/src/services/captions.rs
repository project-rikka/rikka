use rikka_nt_abi::{Plain, UnicodeString};
use rikka_nt_kernel::subsystem::User;

use super::{session, window};
use crate::frame;
use crate::gdi::{GdiObject, LogFont, Paint, RasterOperation, fonts, from_color_ref};
use crate::geometry::{Point, Rect};
use crate::menus;
use crate::session::Session;
use crate::text::{NameOrAtom, read_name};
use crate::windows::{STYLE_CAPTION, STYLE_MAXIMIZE_BOX, STYLE_MINIMIZE_BOX, STYLE_SYSTEM_MENU};

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(super) struct TitleInformation {
    len: u32,
    title: Rect,
    states: [u32; 6],
}

unsafe impl Plain for TitleInformation {}

pub(super) fn title_information(handle: u64, to: User<TitleInformation>) -> bool {
    const FOCUSABLE: u32 = 0x0010_0000;
    const INVISIBLE: u32 = 0x8000;
    const UNAVAILABLE: u32 = 1;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let Some(found) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    let has = |bits: u32| found.style & bits == bits;
    let border = frame::border(found.style, found.extended_style, found.dots);
    let mut title = found.rect.inset(Rect::new(border, border, border, border));
    title.bottom = title.top + frame::caption_height(found.dots);
    let can_resize =
        has(STYLE_SYSTEM_MENU) && found.style & (STYLE_MINIMIZE_BOX | STYLE_MAXIMIZE_BOX) != 0;
    let button = |bit: u32| match (can_resize, has(bit)) {
        (false, _) => INVISIBLE,
        (true, false) => UNAVAILABLE,
        (true, true) => 0,
    };
    let states = if has(STYLE_CAPTION) {
        let close = if has(STYLE_SYSTEM_MENU) { 0 } else { INVISIBLE };
        [
            FOCUSABLE,
            0,
            button(STYLE_MINIMIZE_BOX),
            button(STYLE_MAXIMIZE_BOX),
            INVISIBLE,
            close,
        ]
    } else {
        title = Rect::default();
        [FOCUSABLE | INVISIBLE, 0, 0, 0, 0, 0]
    };
    let information = TitleInformation {
        len: size_of::<TitleInformation>() as u32,
        title,
        states,
    };
    to.write(information).is_ok()
}

const IS_ACTIVE: u32 = 0x0001;
const SHOWS_TEXT: u32 = 0x0008;
const LOOKS_PRESSED: u32 = 0x0010;

fn draw(session: &Session, dc: u32, area: Rect, font: LogFont, title: &str, flags: u32) -> bool {
    const ACTIVE: (usize, usize) = (2, 9);
    const INACTIVE: (usize, usize) = (3, 19);
    const PRESSED: (usize, usize) = (15, 18);
    const GAP: i32 = 4;
    let (background, text) = if flags & LOOKS_PRESSED != 0 {
        PRESSED
    } else if flags & IS_ACTIVE != 0 {
        ACTIVE
    } else {
        INACTIVE
    };
    let color = |index: usize| from_color_ref(session.system_color(index));
    let Some(canvas) = session.gdi.canvas(session, dc) else {
        return true;
    };
    let area = canvas.place(area);
    let fill = Paint::Solid(color(background));
    canvas.fill(session, area, &fill, RasterOperation::PATTERN_COPY);
    if flags & SHOWS_TEXT != 0 {
        let font = fonts().realize(font);
        let at = Point {
            x: area.left + GAP,
            y: area.top + (area.height() - font.height()) / 2,
        };
        canvas.label(session, &font, at, title, color(text), false);
    }
    true
}

pub(super) fn draw_caption(handle: u64, dc: u32, area: User<Rect>, flags: u32) -> bool {
    let (Some(session), Ok(area)) = (session(), area.read()) else {
        return false;
    };
    let title = session
        .windows
        .lock()
        .get(handle as u32)
        .map(|window| window.title.clone());
    let title = title.unwrap_or_default();
    draw(
        session,
        dc,
        area,
        session.dots().title_font(),
        &title,
        flags,
    )
}

pub(super) fn draw_other_caption(
    handle: u64,
    dc: u32,
    area: User<Rect>,
    font: u32,
    _icon: u64,
    text: User<UnicodeString>,
    flags: u32,
) -> bool {
    let Some(text) = text.given() else {
        return draw_caption(handle, dc, area, flags);
    };
    let (Some(session), Ok(area), Ok(NameOrAtom::Name(title))) =
        (session(), area.read(), read_name(text))
    else {
        return false;
    };
    let font = match session.gdi.get(font) {
        Some(GdiObject::Font(font)) => font,
        _ => session.dots().title_font(),
    };
    draw(session, dc, area, font, &title, flags)
}

pub(super) fn measure_bar(
    handle: u64,
    left: i32,
    right: i32,
    _top: i32,
    placed: User<Rect>,
) -> i32 {
    let Some(session) = session() else {
        return 0;
    };
    let found = {
        let windows = session.windows.lock();
        windows
            .get(handle as u32)
            .map(|window| (window.rect, window.identifier as u32))
    };
    let Some((rect, menu)) = found else {
        return 0;
    };
    let rect = match placed.given().map(|placed| placed.read()) {
        None => rect,
        Some(Ok(placed)) => placed,
        Some(Err(_)) => return 0,
    };
    menus::bar_height(session, handle as u32, menu, rect.width() - left - right)
}

pub(super) fn paint_bar(
    handle: u64,
    _dc: u32,
    left: i32,
    right: i32,
    top: i32,
    _is_active: bool,
) -> i32 {
    if let Some(session) = session() {
        menus::paint_bar(session, handle as u32, None);
    }
    measure_bar(handle, left, right, top, User::new(0))
}

pub(super) fn place_popup(
    anchor: User<Point>,
    size: User<Point>,
    flags: u32,
    avoided: User<Rect>,
    to: User<Rect>,
) -> bool {
    const CENTERS_X: u32 = 0x0004;
    const RIGHT_AT_ANCHOR: u32 = 0x0008;
    const CENTERS_Y: u32 = 0x0010;
    const BOTTOM_AT_ANCHOR: u32 = 0x0020;
    const AVOIDS_VERTICALLY: u32 = 0x0040;
    let (Some(session), Ok(anchor), Ok(size)) = (session(), anchor.read(), size.read()) else {
        return false;
    };
    let screen = session.screen();
    let start = |at: i32, len: i32, centers: bool, ends: bool| {
        if centers {
            at - len / 2
        } else if ends {
            at - len
        } else {
            at
        }
    };
    let within = |at: i32, len: i32, first: i32, last: i32| at.min(last - len).max(first);
    let has = |flag: u32| flags & flag != 0;
    let mut left = start(anchor.x, size.x, has(CENTERS_X), has(RIGHT_AT_ANCHOR));
    let mut top = start(anchor.y, size.y, has(CENTERS_Y), has(BOTTOM_AT_ANCHOR));
    left = within(left, size.x, screen.left, screen.right);
    top = within(top, size.y, screen.top, screen.bottom);
    let avoided = avoided.given().and_then(|avoided| avoided.read().ok());
    let placed = Rect::from_size(left, top, size.x, size.y);
    if let Some(avoided) = avoided
        && !placed.intersection(&avoided).is_empty()
    {
        if has(AVOIDS_VERTICALLY) {
            let is_room_below = avoided.bottom + size.y <= screen.bottom;
            let goes_up = has(BOTTOM_AT_ANCHOR) && avoided.top - size.y >= screen.top;
            top = if is_room_below && !goes_up {
                avoided.bottom
            } else {
                avoided.top - size.y
            };
            top = within(top, size.y, screen.top, screen.bottom);
        } else {
            let is_room_right = avoided.right + size.x <= screen.right;
            let goes_left = has(RIGHT_AT_ANCHOR) && avoided.left - size.x >= screen.left;
            left = if is_room_right && !goes_left {
                avoided.right
            } else {
                avoided.left - size.x
            };
            left = within(left, size.x, screen.left, screen.right);
        }
    }
    to.write(Rect::from_size(left, top, size.x, size.y)).is_ok()
}
