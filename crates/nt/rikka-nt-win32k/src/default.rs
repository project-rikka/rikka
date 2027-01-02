use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::User;
use rikka_nt_measures::key::HELD;

use crate::activation;
use crate::app_frame::{self, WM_FRAME_ACTIVATED};
use crate::child_frame::{self, Edge};
use crate::create::{self, size_limits};
use crate::display::Arrangement;
use crate::events::{self, event, object};
use crate::frame;
use crate::gdi::{Paint as Fill, RasterOperation, Target, from_color_ref};
use crate::geometry::{Point, Rect, Region};
use crate::keyboard::{VK_F10, VK_MENU};
use crate::menus;
use crate::messages::{
    Message, WM_ACTIVATE, WM_CANCELMODE, WM_CLOSE, WM_ERASEBKGND, WM_GETICON, WM_KEYDOWN,
    WM_MOUSEACTIVATE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_NCPAINT,
    WM_PAINT, WM_SETCURSOR, WM_SETICON, WM_SETREDRAW, WM_SETTEXT, WM_SHOWWINDOW, WM_SYSCOMMAND,
    WM_SYSKEYDOWN, WM_WINDOWPOSCHANGING, post, send,
};
use crate::mouse::HIT_CLIENT;
use crate::paint;
use crate::position::{self, SHOW_MAXIMIZED, SHOW_MINIMIZED, SHOW_RESTORE, WindowPosition};
use crate::session::Session;
use crate::text::read_terminated;
use crate::windows::{
    Area, EXTENDED_CLIENT_EDGE, EXTENDED_STATIC_EDGE, STYLE_BORDER, STYLE_CHILD,
    STYLE_HORIZONTAL_SCROLL, STYLE_MINIMIZED, STYLE_THICK_FRAME, STYLE_VERTICAL_SCROLL,
    STYLE_VISIBLE, Window,
};

const WM_ICONERASEBKGND: u32 = 0x0027;
const WM_NCLBUTTONDOWN: u32 = 0x00a1;
const WM_NCLBUTTONDBLCLK: u32 = 0x00a3;
const WM_NCRBUTTONUP: u32 = 0x00a5;
const WM_PRINT: u32 = 0x0317;
const WM_PRINTCLIENT: u32 = 0x0318;
const WM_CONTEXTMENU: u32 = 0x007b;
const WM_KEYUP: u32 = 0x0101;
const WM_SYSKEYUP: u32 = 0x0105;
const WM_SYSCHAR: u32 = 0x0106;

pub(crate) const FORWARDED: [u32; 30] = [
    WM_CANCELMODE,
    WM_ACTIVATE,
    WM_SETREDRAW,
    WM_SETTEXT,
    WM_PAINT,
    WM_CLOSE,
    WM_ERASEBKGND,
    WM_SHOWWINDOW,
    WM_SETCURSOR,
    WM_MOUSEACTIVATE,
    WM_ICONERASEBKGND,
    WM_WINDOWPOSCHANGING,
    WM_GETICON,
    WM_SETICON,
    WM_NCCREATE,
    WM_NCDESTROY,
    WM_NCCALCSIZE,
    WM_NCPAINT,
    WM_NCACTIVATE,
    WM_NCLBUTTONDOWN,
    WM_NCLBUTTONDBLCLK,
    WM_NCRBUTTONUP,
    WM_SYSCOMMAND,
    WM_KEYDOWN,
    WM_SYSKEYDOWN,
    WM_KEYUP,
    WM_SYSKEYUP,
    WM_SYSCHAR,
    WM_PRINT,
    WM_FRAME_ACTIVATED,
];

const HIT_CAPTION: u32 = 2;
const HIT_SYSTEM_MENU: u32 = 3;
const HIT_MENU: u32 = 5;
const HIT_MINIMIZE: u32 = 8;
const HIT_MAXIMIZE: u32 = 9;
const HIT_LEFT: u32 = 10;
const HIT_BOTTOM_RIGHT: u32 = 17;
const HIT_CLOSE: u32 = 20;

const COMMAND_SIZE: u64 = 0xf000;
const COMMAND_MOVE: u64 = 0xf010;
const COMMAND_MINIMIZE: u64 = 0xf020;
const COMMAND_MAXIMIZE: u64 = 0xf030;
const COMMAND_CLOSE: u64 = 0xf060;
const COMMAND_KEY_MENU: u64 = 0xf100;
const COMMAND_RESTORE: u64 = 0xf120;
const COMMAND_MASK: u64 = 0xfff0;

const VK_F4: u64 = 0x73;
const ACTIVATE: u64 = 1;
const SYSTEM_COLOR_LIMIT: u64 = 31;
const COLOR_WINDOW_FRAME: usize = 6;
const COLOR_BUTTON_SHADOW: usize = 16;
const COLOR_BUTTON_FACE: usize = 15;
const COLOR_WHITE: usize = 20;
const COLOR_DARK_SHADOW: usize = 21;
const COLOR_LIGHT: usize = 22;

pub(crate) fn set_title(session: &Session, handle: u32, title: String) {
    let mut windows = session.windows.lock();
    if let Some(window) = windows.get_mut(handle) {
        window.title.clone_from(&title);
    }
    windows.publish_title(&session.desktop, handle);
    drop(windows);
    session.display.set_title(handle, title);
    events::raise(session, event::NAME_CHANGED, handle, object::WINDOW);
}

fn background_of(session: &Session, window: &Window) -> Option<u32> {
    let background = {
        let windows = session.windows.lock();
        windows.classes.get(window.class)?.background
    };
    match background {
        0 => None,
        1..=SYSTEM_COLOR_LIMIT => session.color_brush(background as usize - 1),
        brush => Some(brush as u32),
    }
}

fn erase(session: &Session, handle: u32, dc: u32) -> bool {
    let Some(window) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    let Some(brush) = background_of(session, &window) else {
        return false;
    };
    if let Some(canvas) = session.gdi.canvas(session, dc) {
        let fill = session.gdi.paint_of(&canvas, brush);
        let area = canvas.clip.bounds();
        canvas.fill(session, area, &fill, RasterOperation::PATTERN_COPY);
    }
    true
}

pub(crate) fn paint_margin(session: &Session, window: &Window) {
    let target = Target::Window {
        handle: window.handle,
        area: Area::Window,
    };
    let Ok(dc) = session.gdi.create_dc(target, None) else {
        return;
    };
    if let Some(canvas) = session.gdi.canvas(session, dc) {
        let to_window = window.rect.origin().negated();
        let mut around = Region::from(window.rect.offset(to_window));
        around.subtract(&window.client.offset(to_window));
        let color = Fill::Solid(from_color_ref(session.system_color(COLOR_BUTTON_FACE)));
        for part in around.parts() {
            canvas.fill(
                session,
                part.offset(canvas.origin),
                &color,
                RasterOperation::PATTERN_COPY,
            );
        }
    }
    session.gdi.remove(dc);
}

fn paint_frame(session: &Session, handle: u32) {
    let Some(window) = session.windows.lock().get(handle).cloned() else {
        return;
    };
    if window.rect == window.client || window.style & STYLE_VISIBLE == 0 {
        return;
    }
    menus::paint_bar(session, handle, None);
    if frame::is_framed(&window) {
        return;
    }
    paint_margin(session, &window);
    let target = Target::Window {
        handle,
        area: Area::Window,
    };
    let Ok(dc) = session.gdi.create_dc(target, None) else {
        return;
    };
    if let Some(canvas) = session.gdi.canvas(session, dc) {
        let color = |index: usize| Fill::Solid(from_color_ref(session.system_color(index)));
        let fill = |area: Rect, index: usize| {
            canvas.fill(
                session,
                area.offset(canvas.origin),
                &color(index),
                RasterOperation::PATTERN_COPY,
            );
        };
        let mut edge = Rect::from_size(0, 0, window.rect.width(), window.rect.height());
        let mut ring = |light: usize, dark: usize| {
            let Rect {
                left,
                top,
                right,
                bottom,
            } = edge;
            fill(Rect::new(left, top, right, top + 1), dark);
            fill(Rect::new(left, top, left + 1, bottom), dark);
            fill(Rect::new(left, bottom - 1, right, bottom), light);
            fill(Rect::new(right - 1, top, right, bottom), light);
            edge = edge.inset(Rect::new(1, 1, 1, 1));
        };
        if window.extended_style & EXTENDED_CLIENT_EDGE != 0 {
            ring(COLOR_WHITE, COLOR_BUTTON_SHADOW);
            ring(COLOR_LIGHT, COLOR_DARK_SHADOW);
        } else if window.extended_style & EXTENDED_STATIC_EDGE != 0 {
            ring(COLOR_WHITE, COLOR_BUTTON_SHADOW);
        } else if window.style & STYLE_BORDER != 0 {
            ring(COLOR_WINDOW_FRAME, COLOR_WINDOW_FRAME);
        }
    }
    session.gdi.remove(dc);
    if window.style & (STYLE_VERTICAL_SCROLL | STYLE_HORIZONTAL_SCROLL) != 0 {
        crate::scroll::draw(session, handle);
    }
}

fn system_command(session: &Session, handle: u32, command: u64, long: u64) {
    match command & COMMAND_MASK {
        COMMAND_CLOSE => {
            send(session, handle, WM_CLOSE, 0, 0);
        }
        COMMAND_MOVE | COMMAND_SIZE if is_child(session, handle) => {
            let start = Point {
                x: i32::from(long as u16 as i16),
                y: i32::from((long >> 16) as u16 as i16),
            };
            let edge = match command & COMMAND_MASK {
                COMMAND_SIZE => Edge::from_command(command),
                _ => Edge::NONE,
            };
            child_frame::drag(session, handle, edge, start);
        }
        COMMAND_MOVE => session.display.start_move(handle),
        COMMAND_SIZE => {
            const EDGE_COUNT: u64 = 8;
            const EDGES: [u32; 9] = [0, 10, 11, 12, 13, 14, 15, 16, 17];
            let edge = (command & 0xf).min(EDGE_COUNT) as usize;
            session.display.start_resize(handle, EDGES[edge]);
        }
        COMMAND_MINIMIZE => {
            position::show(session, handle, SHOW_MINIMIZED);
        }
        COMMAND_MAXIMIZE => {
            position::show(session, handle, SHOW_MAXIMIZED);
        }
        COMMAND_RESTORE => {
            position::show(session, handle, SHOW_RESTORE);
        }
        COMMAND_KEY_MENU => menus::open_by_key(session, handle, long),
        command => tracing::debug!(command, "unknown system command"),
    }
}

fn is_child(session: &Session, handle: u32) -> bool {
    let windows = session.windows.lock();
    { windows.get(handle) }.is_some_and(|window| window.style & STYLE_CHILD != 0)
}

fn press_frame(session: &Session, handle: u32, hit: u32, long: u64) {
    let is_button = matches!(hit, HIT_MINIMIZE | HIT_MAXIMIZE | HIT_CLOSE);
    if is_button && !child_frame::is_clicked(session, handle, hit) {
        return;
    }
    let command = match hit {
        HIT_CAPTION => COMMAND_MOVE,
        HIT_SYSTEM_MENU => return,
        HIT_MENU => {
            let point = Point {
                x: i32::from(long as u16 as i16),
                y: i32::from((long >> 16) as u16 as i16),
            };
            menus::track_bar(session, handle, point);
            return;
        }
        HIT_LEFT..=HIT_BOTTOM_RIGHT => COMMAND_SIZE | u64::from(hit - HIT_LEFT + 1),
        HIT_MINIMIZE => COMMAND_MINIMIZE,
        HIT_MAXIMIZE if is_restoring(session, handle) => COMMAND_RESTORE,
        HIT_MAXIMIZE => COMMAND_MAXIMIZE,
        HIT_CLOSE => COMMAND_CLOSE,
        crate::scroll::HIT_HORIZONTAL | crate::scroll::HIT_VERTICAL => {
            crate::scroll::track(session, handle, hit, long);
            return;
        }
        _ => return,
    };
    send(session, handle, WM_SYSCOMMAND, command, long);
}

fn is_restoring(session: &Session, handle: u32) -> bool {
    let windows = session.windows.lock();
    windows
        .get(handle)
        .is_some_and(|window| position::arrangement_of(window) != Arrangement::Normal)
}

fn toggle_maximized(session: &Session, handle: u32) {
    let arrangement = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(handle) else {
            return;
        };
        if window.style & STYLE_THICK_FRAME == 0 {
            return;
        }
        position::arrangement_of(window)
    };
    let command = if arrangement == Arrangement::Normal {
        COMMAND_MAXIMIZE
    } else {
        COMMAND_RESTORE
    };
    send(session, handle, WM_SYSCOMMAND, command, 0);
}

fn limit_position(
    session: &Session,
    handle: u32,
    at: User<WindowPosition>,
) -> Result<(), NtStatus> {
    let style = session
        .windows
        .lock()
        .get(handle)
        .map_or(0, |window| window.style);
    if style & (STYLE_CHILD | STYLE_MINIMIZED) != 0 || style & STYLE_THICK_FRAME == 0 {
        return Ok(());
    }
    let mut position = at.read()?;
    if position.flags & position::NO_SIZE != 0 {
        return Ok(());
    }
    let limits = size_limits(session, handle);
    position.width = position.width.clamp(limits[6], limits[8].max(limits[6]));
    position.height = position.height.clamp(limits[7], limits[9].max(limits[7]));
    at.write(position)
}

fn set_cursor(session: &Session, handle: u32, long: u64) -> u64 {
    let hit = i32::from(long as u16 as i16);
    let parent = {
        let windows = session.windows.lock();
        windows
            .get(handle)
            .filter(|window| window.style & STYLE_CHILD != 0)
            .map(|window| window.parent)
    };
    if let Some(parent) = parent
        && send(session, parent, WM_SETCURSOR, handle.into(), long) != 0
    {
        return 1;
    }
    let cursor = if hit == HIT_CLIENT {
        let windows = session.windows.lock();
        let class = windows
            .get(handle)
            .and_then(|window| windows.classes.get(window.class));
        match class.map(|class| class.cursor) {
            Some(0) | None => return 0,
            Some(cursor) => cursor as u32,
        }
    } else {
        session.cursors.for_hit(session, hit)
    };
    session.cursors.select(session, cursor);
    0
}

fn key_down(session: &Session, handle: u32, message: &Message) {
    let has_alt = session
        .input
        .keys()
        .get(usize::from(VK_MENU))
        .is_some_and(|state| state & HELD != 0);
    match message.wide {
        VK_F4 if has_alt => {
            let top = session.windows.lock().top_level(handle);
            post(session, top, WM_SYSCOMMAND, COMMAND_CLOSE, 0);
        }
        key if key == u64::from(VK_F10) => {
            session.is_menu_key_pending(true);
        }
        key if key == u64::from(VK_MENU) => {
            session.is_menu_key_pending(message.long & 1 << 30 == 0);
        }
        _ => {
            session.is_menu_key_pending(false);
        }
    }
}

pub(crate) fn answer(session: &Session, handle: u32, message: &Message, is_ansi: bool) -> u64 {
    let Message {
        number, wide, long, ..
    } = *message;
    match number {
        WM_NCCREATE => {
            const TITLE: usize = 0x38;
            let title = User::<u64>::new(long).byte_offset(TITLE).read();
            if let Ok(title) = title
                && title != 0
                && let Ok(text) = read_terminated(title, is_ansi)
            {
                set_title(session, handle, text);
            }
            1
        }
        WM_SETTEXT => {
            let text = if long == 0 {
                String::new()
            } else {
                read_terminated(long, is_ansi).unwrap_or_default()
            };
            set_title(session, handle, text);
            1
        }
        WM_SETREDRAW => {
            let mut windows = session.windows.lock();
            if let Some(window) = windows.get_mut(handle) {
                if wide != 0 {
                    window.style |= STYLE_VISIBLE;
                } else {
                    window.style &= !STYLE_VISIBLE;
                }
            }
            windows.publish(&session.desktop, handle);
            0
        }
        WM_PAINT => {
            if let Some(painting) = paint::begin(session, handle) {
                paint::end(session, painting.dc as u32);
            }
            0
        }
        WM_ERASEBKGND | WM_ICONERASEBKGND => erase(session, handle, wide as u32).into(),
        WM_CLOSE => {
            create::destroy(session, handle);
            0
        }
        WM_SHOWWINDOW => 0,
        WM_CANCELMODE => {
            if session.windows.lock().attention().capture == handle {
                activation::set_capture(session, 0);
            }
            0
        }
        WM_ACTIVATE => {
            const INACTIVE: u64 = 0;
            const MINIMIZED: u64 = 0xffff_0000;
            if wide & 0xffff != INACTIVE && wide & MINIMIZED == 0 {
                activation::focus(session, handle);
            }
            if let Some(guest) = app_frame::guest_of(session, handle) {
                app_frame::tell_guest(session, guest, wide);
            }
            0
        }
        WM_FRAME_ACTIVATED => {
            if wide != 0 {
                app_frame::take_focus(session, handle);
            }
            0
        }
        WM_SETCURSOR => set_cursor(session, handle, long),
        WM_MOUSEACTIVATE => {
            let parent = {
                let windows = session.windows.lock();
                windows
                    .get(handle)
                    .filter(|window| window.style & STYLE_CHILD != 0)
                    .map(|window| window.parent)
            };
            match parent.map(|parent| send(session, parent, number, wide, long)) {
                Some(0) | None => ACTIVATE,
                Some(answer) => answer,
            }
        }
        WM_WINDOWPOSCHANGING => {
            if let Err(status) = limit_position(session, handle, User::new(long)) {
                tracing::debug!(%status, "unreadable window position");
            }
            0
        }
        WM_NCCALCSIZE => {
            let at = User::<Rect>::new(long);
            let window = session.windows.lock().get(handle).cloned();
            if let (Some(window), Ok(rect)) = (window, at.read()) {
                let bar_height = if window.style & STYLE_CHILD == 0 {
                    let width = frame::bar_width(&window, rect);
                    menus::bar_height(session, handle, window.identifier as u32, width)
                } else {
                    0
                };
                let _ = at.write(frame::default_client(&window, rect, bar_height));
            }
            0
        }
        WM_NCPAINT => {
            paint_frame(session, handle);
            0
        }
        WM_NCACTIVATE => 1,
        WM_NCDESTROY => 0,
        WM_NCLBUTTONDOWN => {
            press_frame(session, handle, wide as u32, long);
            0
        }
        WM_NCLBUTTONDBLCLK => {
            if wide as u32 == HIT_CAPTION {
                toggle_maximized(session, handle);
            } else {
                press_frame(session, handle, wide as u32, long);
            }
            0
        }
        WM_NCRBUTTONUP => {
            send(session, handle, WM_CONTEXTMENU, handle.into(), long);
            0
        }
        WM_SYSCOMMAND => {
            system_command(session, handle, wide, long);
            0
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            key_down(session, handle, message);
            0
        }
        WM_KEYUP | WM_SYSKEYUP => {
            let is_menu_key = matches!(wide as u8, VK_MENU | VK_F10);
            let was_pending = session.is_menu_key_pending(false);
            if is_menu_key && was_pending {
                let top = session.windows.lock().top_level(handle);
                post(session, top, WM_SYSCOMMAND, COMMAND_KEY_MENU, 0);
            }
            0
        }
        WM_SYSCHAR => {
            if wide != 0 {
                let top = session.windows.lock().top_level(handle);
                post(session, top, WM_SYSCOMMAND, COMMAND_KEY_MENU, wide);
            }
            0
        }
        WM_SETICON => {
            let mut windows = session.windows.lock();
            let Some(window) = windows.get_mut(handle) else {
                return 0;
            };
            let slot = if wide == 1 {
                &mut window.icon
            } else {
                &mut window.small_icon
            };
            std::mem::replace(slot, long)
        }
        WM_GETICON => {
            let windows = session.windows.lock();
            windows.get(handle).map_or(0, |window| {
                if wide == 1 {
                    window.icon
                } else {
                    window.small_icon
                }
            })
        }
        WM_PRINT => {
            const CLIENT: u64 = 0x04;
            const ERASE: u64 = 0x08;
            if long & ERASE != 0 {
                send(session, handle, WM_ERASEBKGND, wide, 0);
            }
            if long & CLIENT != 0 {
                send(session, handle, WM_PRINTCLIENT, wide, long);
            }
            0
        }
        number => {
            tracing::debug!(number, "message left to the kernel");
            0
        }
    }
}
