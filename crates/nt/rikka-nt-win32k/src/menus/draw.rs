use std::sync::Arc;

use rikka_nt_abi::Plain;

use super::marks::{self, Mark};
use super::model::{
    Item, STATE_CHECKED, STATE_DEFAULT, TYPE_BAR_BREAK, TYPE_BREAK, TYPE_OWNER_DRAWN, TYPE_RADIO,
    TYPE_RIGHT,
};
use crate::frame;
use crate::gdi::writing::{label_width, without_marks};
use crate::gdi::{Canvas, Font, GdiObject, Paint, RasterOperation, Target, fonts, from_color_ref};
use crate::geometry::{Point, Rect};
use crate::messages::send_structure;
use crate::metrics::Dots;
use crate::session::Session;
use crate::windows::Area;

const COLOR_MENU: usize = 4;
const COLOR_TEXT: usize = 7;
const COLOR_HIGHLIGHT_TEXT: usize = 14;
const COLOR_GRAY_TEXT: usize = 17;
const COLOR_FRAME: usize = 16;
const COLOR_HIGHLIGHT: usize = 29;
const COLOR_BAR: usize = 30;

const BAR_ITEM_HEIGHT: i32 = 19;
const BAR_PADDING: i32 = 8;
const ITEM_HEIGHT: i32 = 22;
const SEPARATOR_HEIGHT: i32 = 7;
const COLUMN_GAP: i32 = 7;
const GUTTER: i32 = 28;
const ARROW_ROOM: i32 = 22;
const TAB_GAP: i32 = 24;
pub(super) const BORDER: i32 = 3;
const MARK_ROOM: i32 = 20;
const ICON_SIZE: i32 = 16;

fn dots() -> Dots {
    Session::current().map_or(Dots(96), Session::dots)
}

pub(super) fn scale(length: i32) -> i32 {
    dots().scale(length)
}

const WM_DRAWITEM: u32 = 0x002b;
const WM_MEASUREITEM: u32 = 0x002c;
const KIND_MENU: u32 = 1;

#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Measure {
    kind: u32,
    control: u32,
    item: u32,
    width: i32,
    height: i32,
    padding: u32,
    data: u64,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Draw {
    kind: u32,
    control: u32,
    item: u32,
    action: u32,
    state: u32,
    padding: u32,
    menu: u64,
    dc: u64,
    rect: Rect,
    data: u64,
}

unsafe impl Plain for Measure {}
unsafe impl Plain for Draw {}

fn font() -> Arc<Font> {
    fonts().realize(dots().title_font())
}

fn average_width(font: &Font) -> i32 {
    const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    (label_width(font, LETTERS) / 26 + 1) / 2
}

fn color(session: &Session, index: usize) -> u32 {
    from_color_ref(session.system_color(index))
}

fn bitmap_size(session: &Session, bitmap: u64) -> Option<(i32, i32)> {
    match session.gdi.get(bitmap as u32)? {
        GdiObject::Bitmap(bitmap) => {
            let surface = bitmap.surface.lock();
            Some((surface.width, surface.height))
        }
        _ => None,
    }
}

fn measure(
    session: &Session,
    font: &Font,
    owner: u32,
    item: &Item,
    is_bar: bool,
) -> (i32, i32, i32) {
    if item.kind & TYPE_OWNER_DRAWN != 0 {
        let asked = Measure {
            kind: KIND_MENU,
            control: 0,
            item: item.identifier,
            width: 0,
            height: scale(ITEM_HEIGHT),
            padding: 0,
            data: item.data,
        };
        let answer = send_structure(session, owner, WM_MEASUREITEM, 0, asked).1;
        let extra = if is_bar {
            2 * average_width(font)
        } else {
            scale(ARROW_ROOM)
        };
        return (answer.width + extra, 0, answer.height);
    }
    if item.is_separator() {
        return (0, 0, scale(SEPARATOR_HEIGHT));
    }
    let text = item.text.as_deref().unwrap_or_default();
    let (name, key) = text.split_once('\t').unwrap_or((text, ""));
    let picture = bitmap_size(session, item.bitmap);
    let (picture_width, picture_height) = picture.unwrap_or_default();
    if is_bar && Mark::of(item).is_some() {
        return (scale(MARK_ROOM), 0, scale(BAR_ITEM_HEIGHT));
    }
    if is_bar {
        let width = label_width(font, name) + picture_width + 2 * scale(BAR_PADDING);
        return (width, 0, scale(BAR_ITEM_HEIGHT));
    }
    let key_width = if key.is_empty() {
        0
    } else {
        label_width(font, key) + scale(TAB_GAP)
    };
    let extra = (picture_width - (scale(GUTTER) - 8)).max(0);
    let width = scale(GUTTER) + extra + label_width(font, name) + scale(ARROW_ROOM);
    (width, key_width, scale(ITEM_HEIGHT).max(picture_height + 4))
}

pub(super) fn arrange_popup(session: &Session, owner: u32, menu: u32) -> (i32, i32) {
    let Some(items) = items_of(session, menu) else {
        return (0, 0);
    };
    let font = font();
    let sizes: Vec<(i32, i32, i32)> = items
        .iter()
        .map(|item| measure(session, &font, owner, item, false))
        .collect();
    let mut rects = vec![Rect::default(); items.len()];
    let (mut left, mut top, mut bottom) = (0, 0, 0);
    let mut start = 0;
    let close_column = |rects: &mut Vec<Rect>, start: usize, end: usize, left: i32| {
        let column = &sizes[start..end];
        let own = column.iter().map(|size| size.0).max().unwrap_or_default();
        let keys = column.iter().map(|size| size.1).max().unwrap_or_default();
        for rect in &mut rects[start..end] {
            rect.right = left + own + keys;
        }
        left + own + keys
    };
    for (index, item) in items.iter().enumerate() {
        if index > start && item.kind & (TYPE_BREAK | TYPE_BAR_BREAK) != 0 {
            left = close_column(&mut rects, start, index, left);
            if item.kind & TYPE_BAR_BREAK != 0 {
                left += scale(COLUMN_GAP);
            }
            start = index;
            top = 0;
        }
        rects[index] = Rect::new(left, top, left, top + sizes[index].2);
        top += sizes[index].2;
        bottom = bottom.max(top);
    }
    let right = close_column(&mut rects, start, items.len(), left);
    let size = (right + 2 * scale(BORDER), bottom + 2 * scale(BORDER));
    store(session, menu, &rects, size);
    size
}

fn items_of(session: &Session, menu: u32) -> Option<Vec<Item>> {
    let windows = session.windows.lock();
    Some(windows.menus.get(menu)?.items.clone())
}

fn store(session: &Session, menu: u32, rects: &[Rect], size: (i32, i32)) {
    let mut windows = session.windows.lock();
    if let Some(menu) = windows.menus.get_mut(menu) {
        for (item, rect) in menu.items.iter_mut().zip(rects) {
            item.rect = *rect;
        }
        (menu.width, menu.height) = size;
    }
    windows.publish_menu(&session.desktop, menu);
}

pub(crate) fn bar_height(session: &Session, owner: u32, menu: u32, width: i32) -> i32 {
    let Some(items) = items_of(session, menu) else {
        return 0;
    };
    if items.is_empty() {
        return 0;
    }
    let font = font();
    let mut rects = Vec::with_capacity(items.len());
    let (mut left, mut top) = (0, 0);
    for item in &items {
        let (item_width, _, height) = measure(session, &font, owner, item, true);
        if left > 0 && left + item_width > width {
            left = 0;
            top += scale(BAR_ITEM_HEIGHT);
        }
        rects.push(Rect::from_size(
            left,
            top,
            item_width,
            height.max(scale(BAR_ITEM_HEIGHT)),
        ));
        left += item_width;
    }
    let first_right = items.iter().position(|item| item.kind & TYPE_RIGHT != 0);
    if let Some(first) = first_right {
        let by = (width - left).max(0);
        for rect in &mut rects[first..] {
            *rect = rect.offset(Point { x: by, y: 0 });
        }
    }
    let height = top + scale(BAR_ITEM_HEIGHT);
    store(session, menu, &rects, (width, height));
    height
}

struct Look {
    background: u32,
    text: u32,
    is_bar: bool,
}

fn draw_glyph(canvas: &Canvas, session: &Session, area: Rect, rows: &[&str], ink: u32) {
    let height = rows.len() as i32;
    let width = rows.first().map_or(0, |row| row.len()) as i32;
    let left = area.left + (area.width() - width) / 2;
    let top = area.top + (area.height() - height) / 2;
    for (y, row) in rows.iter().enumerate() {
        for (x, mark) in row.bytes().enumerate() {
            if mark == b'#' {
                let dot = Rect::from_size(left + x as i32, top + y as i32, 1, 1);
                let paint = Paint::Solid(ink);
                canvas.fill(session, dot, &paint, RasterOperation::PATTERN_COPY);
            }
        }
    }
}

const CHECK_MARK: [&str; 8] = [
    "........##",
    ".......##.",
    "......##..",
    "##...##...",
    ".##.##....",
    "..###.....",
    "...#......",
    "..........",
];
const BULLET: [&str; 6] = [".####.", "######", "######", "######", "######", ".####."];
const ARROW: [&str; 9] = [
    "#....", "##...", "###..", "####.", "#####", "####.", "###..", "##...", "#....",
];

fn draw_item(
    session: &Session,
    canvas: &Canvas,
    font: &Font,
    item: &Item,
    area: Rect,
    look: &Look,
) {
    let fill = |area: Rect, ink: u32| {
        canvas.fill(
            session,
            area,
            &Paint::Solid(ink),
            RasterOperation::PATTERN_COPY,
        );
    };
    fill(area, look.background);
    if item.is_separator() {
        let line = Rect::new(
            area.left + scale(GUTTER),
            area.top + scale(SEPARATOR_HEIGHT) / 2,
            area.right - 4,
            area.top + scale(SEPARATOR_HEIGHT) / 2 + 1,
        );
        fill(line, color(session, COLOR_FRAME));
        return;
    }
    let text = item.text.as_deref().unwrap_or_default();
    let (name, key) = text.split_once('\t').unwrap_or((text, ""));
    let top = area.top + (area.height() - font.height()) / 2;
    let shows_keys = true;
    let mark = Mark::of(item);
    let draw_mark = |mark: Mark, room: Rect| {
        if mark == Mark::Icon {
            let size = scale(ICON_SIZE);
            let left = room.left + (room.width() - size) / 2;
            let top = room.top + (room.height() - size) / 2;
            let place = Rect::from_size(left, top, size, size);
            marks::draw_icon(session, canvas, item.data as u32, place);
        } else {
            draw_glyph(canvas, session, room, mark.rows(), look.text);
        }
    };
    if look.is_bar {
        if let Some(mark) = mark {
            draw_mark(mark, area);
            return;
        }
        let at = Point {
            x: area.left + scale(BAR_PADDING),
            y: top,
        };
        canvas.label(session, font, at, name, look.text, shows_keys);
        return;
    }
    let gutter = Rect::new(
        area.left,
        area.top,
        area.left + scale(GUTTER) - 4,
        area.bottom,
    );
    let picture = bitmap_size(session, item.bitmap);
    if let Some((width, height)) = picture {
        let at = Point {
            x: gutter.left + (gutter.width() - width) / 2,
            y: gutter.top + (gutter.height() - height) / 2,
        };
        draw_picture(session, canvas, item.bitmap as u32, at);
    } else if let Some(mark) = mark {
        draw_mark(mark, gutter);
    } else if item.state & STATE_CHECKED != 0 {
        let rows: &[&str] = if item.kind & TYPE_RADIO != 0 {
            &BULLET
        } else {
            &CHECK_MARK
        };
        draw_glyph(canvas, session, gutter, rows, look.text);
    }
    let extra = picture.map_or(0, |(width, _)| (width - (scale(GUTTER) - 8)).max(0));
    let at = Point {
        x: area.left + scale(GUTTER) + extra,
        y: top,
    };
    canvas.label(session, font, at, name, look.text, shows_keys);
    if item.state & STATE_DEFAULT != 0 {
        let heavier = Point { x: at.x + 1, ..at };
        canvas.label(session, font, heavier, name, look.text, false);
    }
    if !key.is_empty() {
        let at = Point {
            x: area.right - scale(ARROW_ROOM) + 4 - label_width(font, key),
            y: top,
        };
        canvas.label(session, font, at, key, look.text, false);
    }
    if item.submenu != 0 {
        let room = Rect::new(
            area.right - scale(ARROW_ROOM),
            area.top,
            area.right,
            area.bottom,
        );
        draw_glyph(canvas, session, room, &ARROW, look.text);
    }
}

fn draw_picture(session: &Session, canvas: &Canvas, bitmap: u32, at: Point) {
    let Some(GdiObject::Bitmap(bitmap)) = session.gdi.get(bitmap) else {
        return;
    };
    let (pixels, width, height) = {
        let surface = bitmap.surface.lock();
        let has_alpha = surface.format.bits() == 32;
        let pixels: Vec<u32> = (0..surface.height)
            .flat_map(|y| (0..surface.width).map(move |x| (x, y)))
            .map(|(x, y)| surface.read(x, y) | if has_alpha { 0 } else { 0xff00_0000 })
            .collect();
        (pixels, surface.width, surface.height)
    };
    let area = Rect::from_size(at.x, at.y, width, height);
    canvas.compose(session, area, &pixels, width, height);
}

fn draw_by_owner(
    session: &Session,
    owner: u32,
    menu: u32,
    dc: u32,
    item: &Item,
    rect: Rect,
    is_selected: bool,
) {
    const DRAWS_ALL: u32 = 1;
    const SELECTED: u32 = 0x0001;
    const GRAYED: u32 = 0x0002;
    const CHECKED: u32 = 0x0008;
    const DEFAULT: u32 = 0x0020;
    let mut state = 0;
    for (is_set, bit) in [
        (is_selected, SELECTED),
        (!item.is_enabled(), GRAYED),
        (item.state & STATE_CHECKED != 0, CHECKED),
        (item.state & STATE_DEFAULT != 0, DEFAULT),
    ] {
        if is_set {
            state |= bit;
        }
    }
    let asked = Draw {
        kind: KIND_MENU,
        control: 0,
        item: item.identifier,
        action: DRAWS_ALL,
        state,
        padding: 0,
        menu: menu.into(),
        dc: dc.into(),
        rect,
        data: item.data,
    };
    send_structure(session, owner, WM_DRAWITEM, 0, asked);
}

fn draw_items(
    session: &Session,
    (owner, window, menu): (u32, u32, u32),
    corner: Point,
    selected: Option<usize>,
    is_bar: bool,
) {
    let Some(items) = items_of(session, menu) else {
        return;
    };
    let target = Target::Window {
        handle: window,
        area: Area::Window,
    };
    let Ok(dc) = session.gdi.create_dc(target, None) else {
        return;
    };
    if let Some(canvas) = session.gdi.canvas(session, dc) {
        let font = font();
        let bottom = items.iter().map(|item| item.rect.bottom).max();
        for (index, item) in items.iter().enumerate() {
            if !is_bar && index > 0 && item.kind & TYPE_BAR_BREAK != 0 {
                let left = item.rect.left - scale(COLUMN_GAP) / 2 - 1;
                let line = Rect::new(left, 0, left + 1, bottom.unwrap_or_default());
                canvas.fill(
                    session,
                    line.offset(corner).offset(canvas.origin),
                    &Paint::Solid(color(session, COLOR_FRAME)),
                    RasterOperation::PATTERN_COPY,
                );
            }
            let is_selected = selected == Some(index);
            let area = item.rect.offset(corner);
            let background = match (is_selected, is_bar) {
                (true, _) => COLOR_HIGHLIGHT,
                (false, true) => COLOR_BAR,
                (false, false) => COLOR_MENU,
            };
            let text = match (item.is_enabled(), is_selected) {
                (false, _) => COLOR_GRAY_TEXT,
                (true, true) => COLOR_HIGHLIGHT_TEXT,
                (true, false) => COLOR_TEXT,
            };
            if item.kind & TYPE_OWNER_DRAWN != 0 {
                draw_by_owner(session, owner, menu, dc, item, area, is_selected);
                continue;
            }
            let look = Look {
                background: color(session, background),
                text: color(session, text),
                is_bar,
            };
            draw_item(
                session,
                &canvas,
                &font,
                item,
                area.offset(canvas.origin),
                &look,
            );
        }
    }
    session.gdi.remove(dc);
}

pub(super) fn paint_popup(
    session: &Session,
    owner: u32,
    window: u32,
    menu: u32,
    selected: Option<usize>,
) {
    let target = Target::Window {
        handle: window,
        area: Area::Window,
    };
    if let Ok(dc) = session.gdi.create_dc(target, None) {
        if let Some(canvas) = session.gdi.canvas(session, dc) {
            let whole = canvas.clip.bounds();
            for (area, index) in [
                (whole, COLOR_FRAME),
                (whole.inset(Rect::new(1, 1, 1, 1)), COLOR_MENU),
            ] {
                let paint = Paint::Solid(color(session, index));
                canvas.fill(session, area, &paint, RasterOperation::PATTERN_COPY);
            }
        }
        session.gdi.remove(dc);
    }
    let corner = Point {
        x: scale(BORDER),
        y: scale(BORDER),
    };
    draw_items(session, (owner, window, menu), corner, selected, false);
}

pub(super) fn bar_rect(session: &Session, window: u32) -> Option<(u32, Rect)> {
    let windows = session.windows.lock();
    let found = windows.get(window)?;
    let menu = found.identifier as u32;
    let bar = windows.menus.get(menu)?;
    let corner = frame::bar_corner(found);
    let width = frame::bar_width(found, found.rect);
    Some((menu, Rect::from_size(corner.x, corner.y, width, bar.height)))
}

pub(crate) fn paint_bar(session: &Session, window: u32, selected: Option<usize>) {
    let Some((menu, bar)) = bar_rect(session, window) else {
        return;
    };
    let target = Target::Window {
        handle: window,
        area: Area::Window,
    };
    if let Ok(dc) = session.gdi.create_dc(target, None) {
        if let Some(canvas) = session.gdi.canvas(session, dc) {
            let paint = Paint::Solid(color(session, COLOR_BAR));
            let with_line = Rect::new(bar.left, bar.top, bar.right, bar.bottom + 1);
            canvas.fill(
                session,
                with_line.offset(canvas.origin),
                &paint,
                RasterOperation::PATTERN_COPY,
            );
        }
        session.gdi.remove(dc);
    }
    draw_items(
        session,
        (window, window, menu),
        bar.origin(),
        selected,
        true,
    );
}

pub(crate) fn item_on_screen(session: &Session, window: u32, index: usize) -> Option<Rect> {
    let (menu, bar) = bar_rect(session, window)?;
    let windows = session.windows.lock();
    let origin = windows.get(window)?.rect.origin();
    let item = windows.menus.get(menu)?.items.get(index)?;
    Some(item.rect.offset(bar.origin()).offset(origin))
}

pub(super) fn key_of(item: &Item) -> Option<char> {
    without_marks(item.text.as_deref()?)
        .into_iter()
        .find(|(_, is_key)| *is_key)
        .and_then(|(letter, _)| letter.to_lowercase().next())
}
