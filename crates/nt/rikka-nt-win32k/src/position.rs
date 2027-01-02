use std::sync::atomic::Ordering;

use std::sync::Arc;

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::process_id;
use rikka_nt_shared::Mutex;

use crate::activation;
use crate::child_frame;
use crate::child_frame::{WM_ENTERSIZEMOVE, WM_EXITSIZEMOVE, WM_MOVING};
use crate::composed::EXTENDED_NO_BITMAP;
use crate::create;
use crate::display::{
    Arrangement, Contents, Floating, Form, Keyboard, Overlay, Part, Role, Standing,
};
use crate::events::{self, event, object};
use crate::frame;
use crate::gdi::Surface;
use crate::geometry::{Point, Rect, Region};
use crate::input::Configured;
use crate::layout::class;
use crate::messages::{
    Parcel, WM_CHILDACTIVATE, WM_MOVE, WM_SHOWWINDOW, WM_SIZE, WM_WINDOWPOSCHANGED,
    WM_WINDOWPOSCHANGING, send, send_parcel, send_structure,
};
use crate::mouse::packed;
use crate::paint;
use crate::session::Session;
use crate::shell_hooks::shell_news;
use crate::tasks::Task;
use crate::windows::{
    EXTENDED_LAYERED, EXTENDED_MDI_CHILD, EXTENDED_NO_ACTIVATE, EXTENDED_TOOL_WINDOW,
    EXTENDED_TOPMOST, EXTENDED_TRANSPARENT, Look, Overtaking, Place, Reshaping, STYLE_CAPTION,
    STYLE_CHILD, STYLE_MAXIMIZE_BOX, STYLE_MAXIMIZED, STYLE_MINIMIZE_BOX, STYLE_MINIMIZED,
    STYLE_POPUP, STYLE_THICK_FRAME, STYLE_VISIBLE, Sheet, Window, Windows,
};

pub(crate) const NO_SIZE: u32 = 0x0001;
pub(crate) const NO_MOVE: u32 = 0x0002;
pub(crate) const NO_ORDER: u32 = 0x0004;
const UNCHANGED: u32 = NO_SIZE | NO_MOVE | NO_ORDER;
pub(crate) const NO_REDRAW: u32 = 0x0008;
pub(crate) const NO_ACTIVATE: u32 = 0x0010;
pub(crate) const FRAME_CHANGED: u32 = 0x0020;
pub(crate) const SHOW: u32 = 0x0040;
pub(crate) const HIDE: u32 = 0x0080;
const NO_COPY: u32 = 0x0100;
const NO_CHANGING: u32 = 0x0400;
const NO_CLIENT_SIZE: u32 = 0x0800;
const NO_CLIENT_MOVE: u32 = 0x1000;
const STATE_CHANGED: u32 = 0x8000;
const TELLS_SHELL: u32 = 0x1_0000;

const AFTER_TOP: u64 = 0;
const AFTER_BOTTOM: u64 = 1;
const AFTER_TOPMOST: u64 = u64::MAX;
const AFTER_NOT_TOPMOST: u64 = u64::MAX - 1;

const REDRAWS_ON_RESIZE: u32 = 0x0001 | 0x0002;

#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub(crate) struct WindowPosition {
    pub(crate) window: u64,
    pub(crate) after: u64,
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) width: i32,
    pub(crate) height: i32,
    pub(crate) flags: u32,
    pub(crate) padding: u32,
}

unsafe impl Plain for WindowPosition {}

fn place_of(after: u64) -> Place {
    match after {
        AFTER_TOP | AFTER_TOPMOST | AFTER_NOT_TOPMOST => Place::Top,
        AFTER_BOTTOM => Place::Bottom,
        after => Place::Behind(after as u32),
    }
}

fn origin_of(session: &Session, window: &Window) -> Point {
    session.windows.lock().origin_around(window)
}

fn client_for(session: &Session, window: &Window, rect: Rect, position: WindowPosition) -> Rect {
    let mut parcel = Parcel::frame(vec![rect, window.rect, window.client], Some(position));
    send_parcel(session, window.handle, &mut parcel);
    let Some(client) = parcel.into_client() else {
        return rect;
    };
    Rect::new(
        client.left,
        client.top,
        client.right.max(client.left),
        client.bottom.max(client.top),
    )
}

fn is_popup(window: &Window) -> bool {
    const NOT_IN_TASKBAR: u32 = EXTENDED_TOOL_WINDOW | EXTENDED_NO_ACTIVATE | EXTENDED_TOPMOST;
    let is_list = window.style & STYLE_CHILD != 0;
    let is_bare = window.style & (STYLE_POPUP | STYLE_CHILD) != 0
        && window.style & STYLE_CAPTION != STYLE_CAPTION;
    is_bare && (is_list || window.owner != 0 || window.extended_style & NOT_IN_TASKBAR != 0)
}

const MENU_CLASS: &str = "#32768";

fn is_menu(windows: &Windows, window: &Window) -> bool {
    let class = windows.classes.get(window.class);
    class.is_some_and(|class| windows.atoms.text(class.atom) == MENU_CLASS)
}

fn answers_taskbar(session: &Session, window: &Window) -> bool {
    const REACH: i32 = 8;
    let (called_at, pointed) = (session.input.called_at(), session.input.surface());
    let is_plain = window.style & (STYLE_THICK_FRAME | STYLE_MAXIMIZED) == 0
        && !frame::is_framed(window)
        && !covers_screen(session, window);
    let windows = session.windows.lock();
    if let Some(at) = called_at
        && (is_menu(&windows, window) || is_plain && window.rect.has_edge_near(at, REACH))
    {
        return true;
    }
    let is_beside = |other: &u32| {
        let is_of_program = |other: &Window| other.process == window.process;
        *other != window.handle
            && windows.stands_on_desktop(*other)
            && windows.get(*other).is_some_and(is_of_program)
    };
    is_popup(window)
        && (pointed == 0 || windows.stands_on_desktop(pointed))
        && windows.top_levels().iter().any(is_beside)
}

fn floating_of(session: &Session, window: &Window) -> Floating {
    let windows = session.windows.lock();
    let keyboard = if is_menu(&windows, window) {
        Keyboard::Owner(window.owner)
    } else if window.extended_style & EXTENDED_NO_ACTIVATE != 0 {
        Keyboard::None
    } else if window.stands_on_desktop {
        Keyboard::OwnUntilPressedOutside
    } else {
        Keyboard::Own
    };
    Floating {
        at: windows.shown_origin(window.handle).unwrap_or_default(),
        keyboard,
    }
}

fn role_of(session: &Session, window: &Window) -> Role {
    if window.stands_on_desktop {
        return Role::Floating(floating_of(session, window));
    }
    let is_lasting =
        window.owner == 0 && window.extended_style & (EXTENDED_NO_ACTIVATE | EXTENDED_TOPMOST) == 0;
    let stays = is_lasting && session.display.form(window.handle) == Some(Form::Toplevel);
    if !is_popup(window) || stays {
        return Role::Toplevel(standing_of(session, window));
    }
    let floating = floating_of(session, window);
    let windows = session.windows.lock();
    let carries = |handle: &u32| {
        let shown = windows.get(*handle);
        *handle != window.handle
            && *handle != windows.shell_window()
            && shown.is_some_and(Window::is_shown)
            && (!is_lasting || session.display.is_shown_here(*handle))
    };
    let owner = windows.top_level(window.owner);
    let active = windows.attention().active;
    let is_main = |handle: &u32| {
        windows.get(*handle).is_some_and(|main| {
            main.thread == window.thread && main.style & STYLE_MINIMIZED == 0 && !is_popup(main)
        })
    };
    let main = || {
        let mut tops = windows.top_levels().into_iter();
        tops.find(|top| carries(top) && is_main(top))
    };
    let parent = { [owner, active, windows.foreground].into_iter() }
        .find(carries)
        .or_else(|| (active == window.handle).then(main).flatten());
    if let Some(parent) = parent {
        let from = windows.shown_origin(parent).unwrap_or_default();
        let (rect, screen) = (window.rect, session.screen());
        return Role::Popup {
            parent,
            at: Point {
                x: floating.at.x - from.x,
                y: floating.at.y - from.y,
            },
            is_kept_on_screen: [
                rect.left >= screen.left && rect.right <= screen.right,
                rect.top >= screen.top && rect.bottom <= screen.bottom,
            ],
            otherwise: floating,
        };
    }
    drop(windows);
    if is_lasting || window.extended_style & (EXTENDED_TOOL_WINDOW | EXTENDED_NO_ACTIVATE) == 0 {
        Role::Toplevel(standing_of(session, window))
    } else {
        Role::Floating(floating)
    }
}

fn covers_screen(session: &Session, window: &Window) -> bool {
    let screen = session.screen();
    let covers = window.rect.intersection(&screen) == screen;
    covers && window.style & STYLE_CAPTION != STYLE_CAPTION
}

pub(crate) fn is_clicked_through(window: &Window) -> bool {
    const CLICKED_THROUGH: u32 = EXTENDED_LAYERED | EXTENDED_TRANSPARENT;
    window.extended_style & CLICKED_THROUGH == CLICKED_THROUGH
}

fn uncovered(session: &Session, window: &Window) -> Option<Region> {
    let windows = session.windows.lock();
    let mut seen = window.shape();
    let mut is_covered = false;
    for above in windows.top_levels() {
        if above == window.handle {
            break;
        }
        let Some(above) = windows.get(above).filter(|above| {
            let is_solid = above.look.region.is_some() || !above.look.is_translucent();
            let is_shown = above.is_shown() && above.style & STYLE_MINIMIZED == 0;
            is_shown && is_solid && above.extended_style & EXTENDED_NO_BITMAP == 0
        }) else {
            continue;
        };
        if !above.rect.intersection(&window.rect).is_empty() {
            seen.subtract_region(&above.shape());
            is_covered = true;
        }
    }
    if !is_covered {
        return window.look.region.clone();
    }
    seen.offset(window.rect.origin().negated());
    Some(seen)
}

fn contents_of(session: &Session, window: &Window, surface: Arc<Mutex<Surface>>) -> Contents {
    const DROP_SHADOW: u32 = 0x0002_0000;
    let glass = window.composition.glass(window);
    let casts_shadow = || {
        let windows = session.windows.lock();
        let class = windows.classes.get(window.class);
        class.is_some_and(|class| class.style & DROP_SHADOW != 0)
    };
    Contents {
        surface,
        part: frame::shown_part(window),
        casts_shadow: glass.is_some_and(|glass| glass.corners.radius > 0) || casts_shadow(),
        has_frame: frame::is_framed(window),
        can_minimize: frame::sizing_buttons(window) & STYLE_MINIMIZE_BOX != 0,
        can_maximize: frame::sizing_buttons(window) & STYLE_MAXIMIZE_BOX != 0,
        is_resizable: window.style & STYLE_THICK_FRAME != 0,
        is_sized_by_program: window.style & STYLE_MAXIMIZED == 0 && !covers_screen(session, window),
        look: Look {
            is_untouchable: window.look.opacity == 0 || is_clicked_through(window),
            glass,
            region: if is_clicked_through(window) {
                uncovered(session, window)
            } else {
                window.look.region.clone()
            },
            ..window.look.clone()
        },
    }
}

pub(crate) fn size_sheet(session: &Session, handle: u32, rect: Rect) -> bool {
    let (width, height) = (rect.width(), rect.height());
    let keep = Some((Rect::from_size(0, 0, width, height), Point::default()));
    let sized = session.display.resize_surface(handle, width, height, keep);
    if let Err(status) = &sized {
        tracing::error!(%status, width, height, "failed to size layered window");
    }
    sized.is_ok()
}

pub(crate) fn show_sheet(session: &Session, handle: u32) {
    let (top, area) = {
        let windows = session.windows.lock();
        let (top, _) = windows.shown_top(handle);
        let (Some(window), Some(above)) = (windows.get(handle), windows.get(top)) else {
            return;
        };
        (top, window.rect.offset(above.rect.origin().negated()))
    };
    if top != handle {
        session.display.note_pictures(top);
        update_parts(session, handle);
    }
    session.display.damage(top, area);
}

pub(crate) fn refresh_look(session: &Session, handle: u32) {
    let Some(window) = session.windows.lock().get(handle).cloned() else {
        return;
    };
    if window.is_apart() {
        show_sheet(session, handle);
    } else if window.parent == session.root()
        && window.is_shown()
        && let Some(surface) = session.display.surface(handle)
    {
        session
            .display
            .fit(handle, contents_of(session, &window, surface), None);
    }
}

fn corner_of(window: &Window) -> Point {
    let part = frame::shown_part(window);
    let above = if frame::is_framed(window) {
        0
    } else {
        part.top
    };
    Point {
        x: window.rect.left + part.left,
        y: window.rect.top + above,
    }
}

fn standing_of(session: &Session, window: &Window) -> Standing {
    const TOLERANCE: i32 = 2;
    let screen = session.screen();
    let is_middle = |first: i32, last: i32, len: i32| (first + last - len).abs() <= 2 * TOLERANCE;
    let rect = window.rect;
    let is_in_middle_of_screen = is_middle(rect.left, rect.right, screen.width())
        && is_middle(rect.top, rect.bottom, screen.height());
    Standing {
        owners: session.windows.lock().owners(window.handle),
        corner: corner_of(window),
        is_chosen: !is_in_middle_of_screen,
    }
}

pub(crate) fn stand(session: &Session, handle: u32) {
    let window = session.windows.lock().get(handle).cloned();
    if let Some(window) = window
        && window.is_shown()
    {
        let standing = standing_of(session, &window);
        session.display.stand(handle, standing);
    }
}

pub(crate) fn shift(session: &Session, handle: u32, from: Point, by: Point) {
    const WHOLE: u64 = 9;
    let window = session.windows.lock().get(handle).cloned();
    let Some(Window { rect, .. }) = window.filter(|window| corner_of(window) == from) else {
        return;
    };
    send(session, handle, WM_ENTERSIZEMOVE, 0, 0);
    let (_, rect) = send_structure(session, handle, WM_MOVING, WHOLE, rect.offset(by));
    let wanted = WindowPosition {
        window: handle.into(),
        after: 0,
        x: rect.left,
        y: rect.top,
        width: 0,
        height: 0,
        flags: NO_SIZE | NO_ORDER | NO_ACTIVATE,
        padding: 0,
    };
    set(session, handle, wanted, None);
    send(session, handle, WM_EXITSIZEMOVE, 0, 0);
    stand(session, handle);
}

pub(crate) fn follow_cloak(session: &Session, handle: u32) {
    let window = session.windows.lock().get(handle).cloned();
    if let Some(window) = window
        && update_display(session, handle, &window, false, None)
    {
        place_visuals(session, handle);
        update_parts(session, handle);
    }
}

fn update_display(
    session: &Session,
    handle: u32,
    before: &Window,
    has_new_frame: bool,
    serial: Option<u32>,
) -> bool {
    let corner = corner_of(before);
    let before = before.rect;
    let Some(mut window) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    if window.parent != session.root() || session.windows.lock().shell_window() == handle {
        return false;
    }
    let is_shown = window.is_shown();
    if !is_shown {
        session.display.hide(handle);
    }
    if window.style & (STYLE_VISIBLE | STYLE_MINIMIZED) != STYLE_VISIBLE {
        return false;
    }
    let form = session.display.form(handle);
    if is_shown && form.is_none() {
        window.stands_on_desktop = answers_taskbar(session, &window);
        if let Some(shown) = session.windows.lock().get_mut(handle) {
            shown.stands_on_desktop = window.stands_on_desktop;
        }
    }
    let (width, height) = (window.rect.width(), window.rect.height());
    let keep = Rect::from_size(0, 0, before.width(), before.height());
    let surface =
        session
            .display
            .resize_surface(handle, width, height, Some((keep, Point::default())));
    let surface = match surface {
        Ok(surface) => surface,
        Err(status) => {
            tracing::error!(%status, width, height, "failed to size window");
            return false;
        }
    };
    if !is_shown {
        return false;
    }
    let contents = contents_of(session, &window, surface);
    let role = role_of(session, &window);
    let has_moved = before.origin() != window.rect.origin();
    let role = match role {
        Role::Toplevel(standing) if form == Some(Form::Toplevel) => {
            if standing.corner != corner {
                session.display.stand(handle, standing);
            }
            None
        }
        role => (form.is_none() || has_moved).then_some(role),
    };
    let is_shown_anew = role.is_some();
    if let Some(role) = role {
        session
            .display
            .show(handle, role, window.title.clone(), contents);
        if window.style & STYLE_MAXIMIZED != 0 {
            session.display.arrange(handle, Arrangement::Maximized);
        } else if covers_screen(session, &window) {
            session.display.arrange(handle, Arrangement::Fullscreen);
        }
    } else if serial.is_some()
        || has_new_frame
        || (before.width(), before.height()) != (width, height)
    {
        session.display.fit(handle, contents, serial);
        if serial.is_none() && window.style & STYLE_MAXIMIZED == 0 {
            let screen = session.screen();
            let covers = |rect: Rect| rect.intersection(&screen) == screen;
            let is_bare = window.style & STYLE_CAPTION != STYLE_CAPTION;
            match (covers(before), covers(window.rect)) {
                (_, true) if is_bare => session.display.arrange(handle, Arrangement::Fullscreen),
                (true, false) => session.display.arrange(handle, Arrangement::Normal),
                _ => {}
            }
        }
    }
    if window.extended_style & EXTENDED_NO_BITMAP != 0 {
        let nothing_drawn = Rect::from_size(0, 0, width, height);
        session.display.damage(handle, nothing_drawn);
    }
    is_shown_anew
}

pub(crate) fn show_overtaking(session: &Session, overtaken: &[Overtaking]) {
    let mut fronts: Vec<Window> = Vec::new();
    {
        let windows = session.windows.lock();
        let is_shown = |window: &&Window| {
            window.is_shown() && window.process == process_id() && is_popup(window)
        };
        let shown = |handle: u32| windows.get(handle).filter(is_shown);
        for &Overtaking { front, behind } in overtaken {
            if let (Some(front), Some(behind)) = (shown(front), shown(behind))
                && !front.rect.intersection(&behind.rect).is_empty()
                && !windows.owners(behind.handle).contains(&front.handle)
                && !fronts.iter().any(|known| known.handle == front.handle)
            {
                fronts.push(front.clone());
            }
        }
    }
    for window in fronts {
        let role = role_of(session, &window);
        if let Role::Popup { .. } = role
            && let Some(surface) = session.display.surface(window.handle)
        {
            let contents = contents_of(session, &window, surface);
            session
                .display
                .show(window.handle, role, window.title.clone(), contents);
            place_visuals(session, window.handle);
            update_parts(session, window.handle);
        }
    }
}

fn repaint(session: &Session, handle: u32, before: &Window, flags: u32) {
    let (window, is_drawn_into) = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(handle) else {
            return;
        };
        let is_drawn_into = windows.around(window).is_some() && !window.is_apart();
        (window.clone(), is_drawn_into)
    };
    let was_visible = before.style & STYLE_VISIBLE != 0;
    let is_visible = window.style & STYLE_VISIBLE != 0;
    if is_drawn_into && was_visible && (window.rect != before.rect || !is_visible) {
        let mut uncovered = Region::from(before.rect);
        if is_visible {
            uncovered.subtract(&window.rect);
        }
        paint::invalidate(session, window.parent, uncovered, true, true);
    }
    if !is_visible {
        return;
    }
    let class_style = {
        let windows = session.windows.lock();
        windows
            .classes
            .get(window.class)
            .map_or(0, |class| class.style & !class::GLOBAL_STYLE)
    };
    let has_new_size =
        (window.rect.width(), window.rect.height()) != (before.rect.width(), before.rect.height());
    let has_new_client = (window.client.width(), window.client.height())
        != (before.client.width(), before.client.height());
    let is_all_new = !was_visible
        || is_drawn_into && window.rect != before.rect
        || flags & (FRAME_CHANGED | NO_COPY) != 0
        || has_new_client && class_style & REDRAWS_ON_RESIZE != 0;
    let mut region = Region::from(window.rect);
    if !is_all_new {
        if !has_new_size {
            return;
        }
        let moved = Point {
            x: window.rect.left - before.rect.left,
            y: window.rect.top - before.rect.top,
        };
        let kept = before.client.offset(moved).intersection(&window.client);
        region.subtract(&kept);
    }
    paint::invalidate(session, handle, region, true, true);
}

pub(crate) fn set(
    session: &Session,
    handle: u32,
    wanted: WindowPosition,
    serial: Option<u32>,
) -> bool {
    place(session, handle, wanted, serial, true)
}

pub(crate) fn set_untold(session: &Session, handle: u32, wanted: WindowPosition) -> bool {
    place(session, handle, wanted, None, false)
}

fn place(
    session: &Session,
    handle: u32,
    wanted: WindowPosition,
    serial: Option<u32>,
    is_told: bool,
) -> bool {
    let Some(before) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    session.arrangements.fetch_add(1, Ordering::Relaxed);
    let origin = origin_of(session, &before);
    let mut position = wanted;
    position.window = handle.into();
    if position.flags & NO_MOVE != 0 {
        position.x = before.rect.left - origin.x;
        position.y = before.rect.top - origin.y;
    }
    if position.flags & NO_SIZE != 0 {
        position.width = before.rect.width();
        position.height = before.rect.height();
    }
    if is_told && position.flags & NO_CHANGING == 0 {
        position = send_structure(session, handle, WM_WINDOWPOSCHANGING, 0, position).1;
    }
    let Some(before) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    let asked = Rect::of_window(position.x, position.y, position.width, position.height);
    (position.x, position.y) = (asked.left, asked.top);
    (position.width, position.height) = (asked.width(), asked.height());
    let rect = asked.offset(origin);
    let is_visible = before.style & STYLE_VISIBLE != 0;
    let mut flags = position.flags;
    if rect.origin() == before.rect.origin() {
        flags |= NO_MOVE;
    } else {
        flags &= !NO_MOVE;
    }
    if (rect.width(), rect.height()) == (before.rect.width(), before.rect.height()) {
        flags |= NO_SIZE;
    } else {
        flags &= !NO_SIZE;
    }
    if is_visible {
        flags &= !SHOW;
    } else {
        flags &= !HIDE;
    }
    let client = if !is_told {
        let (rect_before, client) = (before.rect, before.client);
        rect.inset(Rect::new(
            client.left - rect_before.left,
            client.top - rect_before.top,
            rect_before.right - client.right,
            rect_before.bottom - client.bottom,
        ))
    } else if flags & NO_SIZE == 0 || flags & FRAME_CHANGED != 0 {
        position.flags = flags;
        client_for(session, &before, rect, position)
    } else {
        before.client.offset(Point {
            x: rect.left - before.rect.left,
            y: rect.top - before.rect.top,
        })
    };
    tracing::debug!(
        handle = format_args!("{handle:#x}"),
        ?rect,
        ?client,
        flags = format_args!("{flags:#x}"),
        "window placed"
    );
    let (before, rect, client, origin, mut overtaken) = {
        let mut windows = session.windows.lock();
        let Some(origin_now) = { windows.get(handle) }.map(|window| windows.origin_around(window))
        else {
            return false;
        };
        let drift = Point {
            x: origin_now.x - origin.x,
            y: origin_now.y - origin.y,
        };
        let (rect, client) = (rect.offset(drift), client.offset(drift));
        let Some(window) = windows.get_mut(handle) else {
            return false;
        };
        let before = window.clone();
        let moved = Point {
            x: client.left - before.client.left,
            y: client.top - before.client.top,
        };
        window.rect = rect;
        window.client = client;
        window.update.offset(moved);
        if flags & SHOW != 0 {
            window.style |= STYLE_VISIBLE;
        }
        if flags & HIDE != 0 {
            window.style &= !STYLE_VISIBLE;
            window.update = Region::default();
        }
        match position.after {
            AFTER_TOPMOST if flags & NO_ORDER == 0 => {
                window.extended_style |= EXTENDED_TOPMOST;
            }
            AFTER_NOT_TOPMOST if flags & NO_ORDER == 0 => {
                window.extended_style &= !EXTENDED_TOPMOST;
            }
            _ => {}
        }
        if window.style & (STYLE_MAXIMIZED | STYLE_MINIMIZED) == 0 {
            window.normal = rect;
        }
        if moved != Point::default() {
            for child in &before.children {
                windows.translate(&session.desktop, *child, moved);
            }
        }
        windows.publish(&session.desktop, handle);
        let overtaken = if flags & NO_ORDER == 0 {
            windows.restack(&session.desktop, handle, place_of(position.after))
        } else {
            Vec::new()
        };
        (before, rect, client, origin_now, overtaken)
    };
    if before.sheet == Sheet::Painted && flags & NO_SIZE == 0 {
        size_sheet(session, handle, rect);
    }
    if update_display(session, handle, &before, flags & FRAME_CHANGED != 0, serial) {
        overtaken.retain(|passed| passed.front != handle);
    }
    if is_visible {
        show_overtaking(session, &overtaken);
    }
    if flags & (NO_SIZE | NO_MOVE) != NO_SIZE | NO_MOVE || flags & SHOW != 0 {
        place_visuals(session, handle);
    }
    if flags & UNCHANGED != UNCHANGED || flags & (SHOW | HIDE | FRAME_CHANGED) != 0 {
        update_parts(session, handle);
    }
    if flags & NO_REDRAW == 0 {
        repaint(session, handle, &before, flags);
    }
    let is_child = before.style & STYLE_CHILD != 0;
    if flags & (NO_ACTIVATE | HIDE) == 0 {
        if is_child {
            send(session, handle, WM_CHILDACTIVATE, 0, 0);
        } else {
            activation::activate(session, handle, false);
        }
    }
    if flags & HIDE != 0 {
        pass_activation_on(session, handle);
    }
    let size = |rect: &Rect| (rect.width(), rect.height());
    if size(&client) == size(&before.client) {
        flags |= NO_CLIENT_SIZE;
    }
    if client.origin() == before.client.origin() {
        flags |= NO_CLIENT_MOVE;
    }
    let has_changed = flags & UNCHANGED != UNCHANGED
        || flags & (SHOW | HIDE | FRAME_CHANGED | STATE_CHANGED) != 0;
    if has_changed && is_told {
        position.flags = flags;
        position.x = rect.left - origin.x;
        position.y = rect.top - origin.y;
        send_structure(session, handle, WM_WINDOWPOSCHANGED, 0, position);
    }
    if has_changed {
        raise_events(session, handle, before.parent, flags);
    }
    if flags & TELLS_SHELL != 0 {
        let hooks = &session.shell_hooks;
        hooks.tell_shell(session, shell_news::PLACED, handle);
    }
    true
}

fn raise_events(session: &Session, handle: u32, parent: u32, flags: u32) {
    let raise = |number, window| events::raise(session, number, window, object::WINDOW);
    if flags & SHOW != 0 {
        raise(event::SHOWN, handle);
    }
    if flags & HIDE != 0 {
        raise(event::HIDDEN, handle);
    }
    if flags & (NO_SIZE | NO_MOVE) != NO_SIZE | NO_MOVE {
        raise(event::PLACE_CHANGED, handle);
    }
    if flags & NO_ORDER == 0 {
        raise(event::REORDERED, parent);
    }
}

pub(crate) fn note_painted(session: &Session, handle: u32) {
    if let Some(window) = session.windows.lock().get_mut(handle) {
        window.is_painted = true;
    }
    update_parts(session, handle);
}

pub(crate) fn parts_of(session: &Session, windows: &Windows, top: u32) -> Vec<Part> {
    let mut parts = windows.parts(top);
    for part in &mut parts {
        part.overlay = { windows.get(part.window) }
            .filter(|window| window.is_apart())
            .and_then(|window| {
                Some(Overlay {
                    surface: session.display.surface(part.window)?,
                    look: window.look.clone(),
                })
            });
    }
    parts
}

pub(crate) fn update_parts(session: &Session, handle: u32) {
    let (top, parts) = {
        let windows = session.windows.lock();
        let (top, _) = windows.shown_top(handle);
        if !session.display.has_pictures(top) {
            return;
        }
        (top, parts_of(session, &windows, top))
    };
    session.display.set_parts(top, parts);
}

fn place_visuals(session: &Session, handle: u32) {
    let family = session.windows.lock().family(handle);
    let own = process_id();
    for (window, thread) in family {
        let Some(thread) = session.threads.get(thread) else {
            continue;
        };
        let task = Task::PlaceVisuals(window);
        if thread.process == own {
            task.perform(session);
        } else {
            thread.queue.post_task(task);
        }
    }
}

fn pass_activation_on(session: &Session, handle: u32) {
    let (is_active, is_foreground, next) = {
        let windows = session.windows.lock();
        (
            windows.attention().active == handle,
            windows.foreground == handle,
            windows.successor(handle),
        )
    };
    if is_active {
        match next {
            Some(next) => activation::activate(session, next, false),
            None => activation::deactivate(session, handle),
        }
    }
    if is_foreground {
        session.set_foreground(next.unwrap_or_default());
    }
}

fn pass_focus_to_parent(session: &Session, handle: u32) {
    let parent = {
        let windows = session.windows.lock();
        if !windows.is_within(windows.attention().focus, handle) {
            return;
        }
        windows
            .get(handle)
            .map(|window| window.parent)
            .filter(|parent| *parent != session.root())
    };
    activation::set_focus(session, parent.unwrap_or(0));
}

pub(crate) const SHOW_HIDE: u32 = 0;
pub(crate) const SHOW_NORMAL: u32 = 1;
pub(crate) const SHOW_MINIMIZED: u32 = 2;
pub(crate) const SHOW_MAXIMIZED: u32 = 3;
pub(crate) const SHOW_NO_ACTIVATE: u32 = 4;
pub(crate) const SHOW_SHOW: u32 = 5;
const SHOW_MINIMIZE: u32 = 6;
const SHOW_MIN_NO_ACTIVE: u32 = 7;
pub(crate) const SHOW_UNACTIVATED: u32 = 8;
pub(crate) const SHOW_RESTORE: u32 = 9;
const SHOW_DEFAULT: u32 = 10;

pub(crate) fn show(session: &Session, handle: u32, how: u32) -> bool {
    let Some(before) = session.windows.lock().get(handle).cloned() else {
        return false;
    };
    let was_visible = before.style & STYLE_VISIBLE != 0;
    let is_child = before.style & STYLE_CHILD != 0;
    let arrangement = match how {
        SHOW_HIDE => {
            if was_visible {
                send(session, handle, WM_SHOWWINDOW, 0, 0);
                let flags = HIDE | NO_SIZE | NO_MOVE | NO_ORDER | NO_ACTIVATE;
                let position = WindowPosition {
                    flags,
                    ..WindowPosition::default()
                };
                set(session, handle, position, None);
                pass_focus_to_parent(session, handle);
            }
            return was_visible;
        }
        SHOW_MAXIMIZED => Some(Arrangement::Maximized),
        SHOW_MINIMIZED | SHOW_MINIMIZE | SHOW_MIN_NO_ACTIVE => Some(Arrangement::Minimized),
        SHOW_NORMAL | SHOW_NO_ACTIVATE | SHOW_RESTORE | SHOW_DEFAULT => Some(Arrangement::Normal),
        _ => None,
    };
    let mut flags = SHOW | NO_SIZE | NO_MOVE;
    if is_child && before.extended_style & EXTENDED_MDI_CHILD == 0 {
        flags |= NO_ACTIVATE | NO_ORDER;
    }
    if matches!(
        how,
        SHOW_NO_ACTIVATE | SHOW_UNACTIVATED | SHOW_MIN_NO_ACTIVE
    ) {
        flags |= NO_ACTIVATE | NO_ORDER;
    }
    let present = arrangement_of(&before);
    let wanted = match arrangement {
        Some(Arrangement::Normal)
            if present == Arrangement::Minimized && before.returns_to_maximized =>
        {
            Some(Arrangement::Maximized)
        }
        wanted => wanted,
    };
    if let Some(wanted) = wanted
        && (wanted != present || !was_visible && wanted == Arrangement::Maximized)
    {
        if was_visible {
            let keeps_place = NO_ACTIVATE | NO_ORDER;
            let flags = if wanted == Arrangement::Minimized {
                keeps_place
            } else {
                flags & keeps_place
            };
            if !is_child {
                session.display.arrange(handle, wanted);
            }
            rearrange(session, handle, Change::to(wanted, flags));
            if wanted == Arrangement::Minimized {
                events::raise(session, event::MINIMIZE_BEGAN, handle, object::WINDOW);
                if !is_child {
                    activation::deactivate(session, handle);
                }
            } else if present == Arrangement::Minimized {
                events::raise(session, event::MINIMIZE_ENDED, handle, object::WINDOW);
            }
            return true;
        }
        if wanted != Arrangement::Minimized || is_child {
            rearrange(
                session,
                handle,
                Change::to(wanted, NO_ACTIVATE | NO_ORDER | NO_REDRAW),
            );
        }
    }
    if !was_visible {
        send(session, handle, WM_SHOWWINDOW, 1, 0);
    } else if flags & NO_ACTIVATE != 0 {
        return true;
    }
    let position = WindowPosition {
        flags,
        ..WindowPosition::default()
    };
    set(session, handle, position, None);
    let awaits_size = {
        let mut windows = session.windows.lock();
        let window = windows.get_mut(handle);
        window.is_some_and(|window| std::mem::take(&mut window.awaits_size))
    };
    if awaits_size {
        tell_size(session, handle);
    }
    was_visible
}

pub(crate) fn arrange_as_created(session: &Session, handle: u32) {
    let arrangement = {
        let mut windows = session.windows.lock();
        let Some(window) = windows.get_mut(handle) else {
            return;
        };
        let arrangement = arrangement_of(window);
        window.style &= !(STYLE_MINIMIZED | STYLE_MAXIMIZED);
        arrangement
    };
    if arrangement != Arrangement::Normal {
        let unseen = NO_ACTIVATE | NO_ORDER | NO_REDRAW;
        rearrange(session, handle, Change::to(arrangement, unseen));
    }
}

pub(crate) fn tell_size(session: &Session, handle: u32) {
    const MAXIMIZED: u64 = 2;
    let Some(window) = session.windows.lock().get(handle).cloned() else {
        return;
    };
    let origin = origin_of(session, &window);
    let how = match arrangement_of(&window) {
        Arrangement::Maximized => MAXIMIZED,
        _ => 0,
    };
    let client = window.client;
    let size = u64::from(client.width() as u16) | u64::from(client.height() as u16) << 16;
    send(session, handle, WM_SIZE, how, size);
    let corner = Point {
        x: client.left - origin.x,
        y: client.top - origin.y,
    };
    send(session, handle, WM_MOVE, 0, packed(corner));
}

pub(crate) fn arrangement_of(window: &Window) -> Arrangement {
    if window.style & STYLE_MINIMIZED != 0 {
        Arrangement::Minimized
    } else if window.style & STYLE_MAXIMIZED != 0 {
        Arrangement::Maximized
    } else {
        Arrangement::Normal
    }
}

#[derive(Clone, Copy, Debug)]
struct Change {
    arrangement: Arrangement,
    size: Option<(i32, i32)>,
    flags: u32,
    serial: Option<u32>,
}

impl Change {
    fn to(arrangement: Arrangement, flags: u32) -> Self {
        Self {
            arrangement,
            size: None,
            flags,
            serial: None,
        }
    }
}

fn rect_for(session: &Session, window: &Window, arrangement: Arrangement) -> Rect {
    const MINIMIZED_CORNER: i32 = -32000;
    const MINIMIZED_WIDTH: i32 = 160;
    const MINIMIZED_HEIGHT: i32 = 31;
    match arrangement {
        Arrangement::Normal => window.normal,
        Arrangement::Minimized if window.style & STYLE_CHILD != 0 => {
            child_frame::minimized_place(session, window)
        }
        Arrangement::Minimized => Rect::from_size(
            MINIMIZED_CORNER,
            MINIMIZED_CORNER,
            MINIMIZED_WIDTH,
            MINIMIZED_HEIGHT,
        ),
        Arrangement::Fullscreen => session.screen(),
        Arrangement::Maximized => {
            let [_, _, width, height, x, y, ..] = create::size_limits(session, window.handle);
            Rect::from_size(x, y, width, height).offset(origin_of(session, window))
        }
    }
}

fn rearrange(session: &Session, handle: u32, change: Change) {
    let swap = |next: Reshaping| {
        let mut windows = session.windows.lock();
        let window = windows.get_mut(handle)?;
        Some(std::mem::replace(&mut window.reshaping, next))
    };
    let before = swap(Reshaping::Ongoing { asked: None });
    rearrange_at_once(session, handle, change);
    let asked = match swap(before.unwrap_or_default()) {
        Some(Reshaping::Ongoing { asked }) => asked,
        _ => None,
    };
    if let Some(asked) = asked {
        follow(session, handle, asked);
    }
}

fn rearrange_at_once(session: &Session, handle: u32, change: Change) {
    let (window, before) = {
        let mut windows = session.windows.lock();
        let Some(window) = windows.get_mut(handle) else {
            return;
        };
        let before = arrangement_of(window);
        window.style &= !(STYLE_MINIMIZED | STYLE_MAXIMIZED);
        match change.arrangement {
            Arrangement::Maximized => window.style |= STYLE_MAXIMIZED,
            Arrangement::Minimized => {
                window.style |= STYLE_MINIMIZED;
                window.returns_to_maximized = before == Arrangement::Maximized;
            }
            Arrangement::Normal | Arrangement::Fullscreen => {}
        }
        let window = window.clone();
        windows.publish(&session.desktop, handle);
        (window, before)
    };
    let is_hidden = window.style & STYLE_VISIBLE == 0;
    let is_arranged_anew = before != arrangement_of(&window)
        || is_hidden && change.arrangement == Arrangement::Maximized;
    let fills_screen = matches!(
        change.arrangement,
        Arrangement::Maximized | Arrangement::Fullscreen
    );
    let mut rect = if is_arranged_anew || fills_screen {
        rect_for(session, &window, change.arrangement)
    } else {
        window.rect
    };
    if let Some((width, height)) = change.size {
        let mut sized = window.clone();
        if change.arrangement == Arrangement::Maximized {
            sized.rect = rect;
        }
        let shown = frame::shown_part(&sized);
        let shares = |asked: i32, whole: i32, shown: i32, present: i32| {
            if asked == 0 {
                present
            } else {
                asked + whole - shown
            }
        };
        let width = shares(width, sized.rect.width(), shown.width(), rect.width());
        let height = shares(height, sized.rect.height(), shown.height(), rect.height());
        rect = Rect::from_size(rect.left, rect.top, width, height);
    }
    let mut flags = change.flags;
    if is_arranged_anew {
        flags |= FRAME_CHANGED | STATE_CHANGED;
    }
    let origin = origin_of(session, &window);
    let position = WindowPosition {
        x: rect.left - origin.x,
        y: rect.top - origin.y,
        width: rect.width(),
        height: rect.height(),
        flags,
        ..WindowPosition::default()
    };
    set(session, handle, position, change.serial);
}

pub(crate) fn follow(session: &Session, handle: u32, configured: Configured) {
    let window = {
        let mut windows = session.windows.lock();
        let Some(window) = windows.get_mut(handle) else {
            return;
        };
        if let Reshaping::Ongoing { asked } = &mut window.reshaping {
            *asked = Some(configured);
            return;
        }
        window.clone()
    };
    let arrangement = if configured.is_fullscreen {
        Arrangement::Fullscreen
    } else if configured.is_maximized {
        Arrangement::Maximized
    } else {
        Arrangement::Normal
    };
    let present = arrangement_of(&window);
    if present == Arrangement::Minimized && !configured.is_active {
        return;
    }
    let is_same = match arrangement {
        Arrangement::Fullscreen => present == Arrangement::Normal,
        arrangement => present == arrangement,
    };
    if configured.size.is_none() && is_same {
        return;
    }
    let change = Change {
        arrangement,
        size: configured.size,
        flags: NO_ORDER | NO_ACTIVATE,
        serial: configured.size.map(|_| configured.serial),
    };
    rearrange(session, handle, change);
}
