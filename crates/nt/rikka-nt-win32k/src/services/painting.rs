use rikka_nt_kernel::subsystem::User;

use super::{session, window};

use crate::gdi::{Paint as Filling, RasterOperation, Target, blits, draw, from_color_ref};
use crate::geometry::{Point, Rect, Region};
use crate::paint::{self, Paint};
use crate::session::Session;
use crate::windows::{Area, STYLE_CHILD, STYLE_CLIP_CHILDREN};

const WINDOW_DC: u32 = 0x0001;
const NO_CLIP_CHILDREN_DC: u32 = 0x0008;
const EXCLUDE_REGION: u32 = 0x0040;
const INTERSECT_REGION: u32 = 0x0080;
const INTERSECT_UPDATE: u32 = 0x0200;
const HAS_OWN_DC: u32 = 0x0020;

fn make_dc(session: &Session, handle: u32, area: Area, limit: Option<Region>) -> u32 {
    let target = Target::Window { handle, area };
    session.gdi.create_dc(target, limit).unwrap_or_default()
}

pub(super) fn dc_extended(handle: u64, region: u32, flags: u32) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    if handle == 0 || handle as u32 == session.root() {
        return session
            .gdi
            .create_dc(Target::Screen, None)
            .unwrap_or_default();
    }
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let (style, class_style, own_dc, whole, client, update) = {
        let windows = session.windows.lock();
        let Some(found) = windows.get(handle) else {
            return 0;
        };
        let class_style = windows
            .classes
            .get(found.class)
            .map_or(0, |class| class.style);
        (
            found.style,
            class_style,
            found.own_dc,
            found.rect,
            found.client,
            found.update.clone(),
        )
    };
    let area = if flags & WINDOW_DC != 0 {
        Area::Window
    } else if flags & NO_CLIP_CHILDREN_DC != 0 || style & STYLE_CLIP_CHILDREN != 0 {
        Area::ClientWithoutChildren
    } else {
        Area::Client
    };
    let is_plain = flags & !NO_CLIP_CHILDREN_DC == 0 && region == 0;
    if class_style & HAS_OWN_DC != 0 && is_plain {
        if own_dc != 0 {
            return own_dc;
        }
        let made = make_dc(session, handle, area, None);
        if let Some(window) = session.windows.lock().get_mut(handle) {
            window.own_dc = made;
        }
        return made;
    }
    let mut limit = None;
    if flags & INTERSECT_UPDATE != 0 {
        limit = Some(update);
    }
    if let Some(region) = session.gdi.region(region) {
        let given = region.get();
        if flags & INTERSECT_REGION != 0 {
            limit = Some(given);
        } else if flags & EXCLUDE_REGION != 0 {
            let mut left = Region::from(if area == Area::Window { whole } else { client });
            left.subtract_region(&given);
            limit = Some(left);
        }
    }
    make_dc(session, handle, area, limit)
}

pub(super) fn dc(handle: u64) -> u32 {
    dc_extended(handle, 0, 0)
}

pub(super) fn window_dc(handle: u64) -> u32 {
    dc_extended(handle, 0, WINDOW_DC)
}

pub(super) fn release_dc(dc: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    session.is_own_dc(dc) || session.gdi.remove(dc)
}

pub(super) fn begin(handle: u64, to: User<Paint>) -> u32 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    crate::caret::hide(session, handle);
    match paint::begin(session, handle) {
        Some(painting) if to.write(painting).is_ok() => painting.dc as u32,
        _ => 0,
    }
}

pub(super) fn end(handle: u64, from: User<Paint>) -> bool {
    let (Some(session), Ok(painting)) = (session(), from.read()) else {
        return false;
    };
    session.gdi.remove(painting.dc as u32);
    crate::caret::show(session, handle as u32);
    true
}

fn on_screen(session: &Session, handle: u32, rect: User<Rect>) -> Result<Option<Region>, ()> {
    let Some(rect) = rect.given() else {
        return Ok(None);
    };
    let rect = rect.read().map_err(|_| ())?;
    let origin = session
        .windows
        .lock()
        .get(handle)
        .map(|window| window.client.origin())
        .ok_or(())?;
    Ok(Some(rect.offset(origin).into()))
}

fn region_on_screen(session: &Session, handle: u32, region: u32) -> Option<Region> {
    let mut region = session.gdi.region(region)?.get();
    let origin = session.windows.lock().get(handle)?.client.origin();
    region.offset(origin);
    Some(region)
}

pub(super) fn redraw(handle: u64, rect: User<Rect>, region: u32, flags: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let handle = match handle {
        0 => session.root(),
        handle => match window(session, handle) {
            Some(handle) => handle,
            None => return false,
        },
    };
    let area = if region != 0 {
        region_on_screen(session, handle, region)
    } else {
        match on_screen(session, handle, rect) {
            Ok(area) => area,
            Err(()) => return false,
        }
    };
    paint::redraw(session, handle, area, flags)
}

pub(super) fn invalidate_rect(handle: u64, rect: User<Rect>, erases: bool) -> bool {
    let erase = if erases { paint::REDRAW_ERASE } else { 0 };
    redraw(handle, rect, 0, paint::REDRAW_INVALIDATE | erase)
}

pub(super) fn invalidate_region(handle: u64, region: u32, erases: bool) -> bool {
    let erase = if erases { paint::REDRAW_ERASE } else { 0 };
    redraw(
        handle,
        User::new(0),
        region,
        paint::REDRAW_INVALIDATE | erase,
    )
}

const VALIDATE: u32 = 0x0008;
const WITHOUT_CHILDREN: u32 = 0x0040;

pub(super) fn validate_rect(handle: u64, rect: User<Rect>) -> bool {
    redraw(handle, rect, 0, VALIDATE | WITHOUT_CHILDREN)
}

pub(super) fn validate_region(handle: u64, region: u32) -> bool {
    redraw(handle, User::new(0), region, VALIDATE | WITHOUT_CHILDREN)
}

pub(super) fn update(handle: u64) -> bool {
    let Some(session) = session() else {
        return false;
    };
    match window(session, handle) {
        Some(handle) => {
            paint::update_now(session, handle);
            true
        }
        None => false,
    }
}

fn update_region_of(session: &Session, handle: u32) -> Option<Region> {
    let windows = session.windows.lock();
    let window = windows.get(handle)?;
    let mut update = window.update.clone();
    update.offset(window.client.origin().negated());
    Some(update)
}

pub(super) fn update_rect(handle: u64, to: User<Rect>, erases: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(update) = update_region_of(session, handle as u32) else {
        return false;
    };
    if erases {
        const ERASE_NOW: u32 = 0x0200;
        paint::redraw(session, handle as u32, None, ERASE_NOW);
    }
    (to.is_null() || to.write(update.bounds()).is_ok()) && !update.is_empty()
}

pub(super) fn update_region(handle: u64, region: u32, _erases: bool) -> i32 {
    let Some(session) = session() else {
        return 0;
    };
    let (Some(update), Some(to)) = (
        update_region_of(session, handle as u32),
        session.gdi.region(region),
    ) else {
        return 0;
    };
    to.set(update) as i32
}

fn scroll_pixels(session: &Session, dc: u32, by: Point, area: Rect, clip: Rect) -> Region {
    let target = area.offset(by).intersection(&clip);
    let source = target.offset(by.negated()).intersection(&clip);
    let target = source.offset(by);
    const SOURCE_COPY: u32 = 0x00cc_0020;
    if !target.is_empty() {
        blits::bit_blt(
            dc,
            target.left,
            target.top,
            target.width(),
            target.height(),
            dc,
            source.left,
            source.top,
            SOURCE_COPY,
            u32::MAX,
            0,
        );
    }
    let mut uncovered = Region::from(area.intersection(&clip));
    uncovered.subtract(&target);
    let _ = session;
    uncovered
}

#[allow(clippy::too_many_arguments)]
pub(super) fn scroll_window(
    handle: u64,
    x: i32,
    y: i32,
    area: User<Rect>,
    clip: User<Rect>,
    region: u32,
    to: User<Rect>,
    flags: u32,
) -> i32 {
    const MOVES_CHILDREN: u32 = 1;
    const INVALIDATES: u32 = 2;
    const ERASES: u32 = 4;
    let Some(session) = session() else {
        return 0;
    };
    let Some(handle) = window(session, handle) else {
        return 0;
    };
    let (client, children, pending) = {
        let windows = session.windows.lock();
        let Some(found) = windows.get(handle) else {
            return 0;
        };
        (found.client, found.children.clone(), found.update.clone())
    };
    let whole = Rect::from_size(0, 0, client.width(), client.height());
    let or_whole = |rect: User<Rect>| match rect.given().map(User::read) {
        Some(Ok(rect)) => rect,
        _ => whole,
    };
    let (area, clip) = (or_whole(area), or_whole(clip).intersection(&whole));
    let by = Point { x, y };
    crate::caret::hide(session, handle);
    let dc = make_dc(session, handle, Area::Client, None);
    let mut uncovered = scroll_pixels(session, dc, by, area, clip);
    session.gdi.remove(dc);
    if !pending.is_empty() {
        let mut moved = pending.clone();
        moved.offset(client.origin().negated());
        moved.offset(by);
        moved.clip(&clip);
        uncovered.add_region(&moved);
    }
    if flags & MOVES_CHILDREN != 0 {
        let mut windows = session.windows.lock();
        for child in children {
            let is_inside = windows.get(child).is_some_and(|child| {
                let rect = child.rect.offset(client.origin().negated());
                !rect.intersection(&area).is_empty()
            });
            if is_inside {
                windows.translate(&session.desktop, child, by);
            }
        }
    }
    if let Some(region) = session.gdi.region(region) {
        region.set(uncovered.clone());
    }
    if let Some(to) = to.given() {
        let _ = to.write(uncovered.bounds());
    }
    if flags & INVALIDATES != 0 {
        let mut on_screen = uncovered.clone();
        on_screen.offset(client.origin());
        paint::invalidate(session, handle, on_screen, flags & ERASES != 0, false);
    }
    crate::caret::show(session, handle);
    match uncovered.parts().len() {
        0 => 1,
        1 => 2,
        _ => 3,
    }
}

pub(super) fn scroll_dc(
    dc: u32,
    x: i32,
    y: i32,
    area: User<Rect>,
    clip: User<Rect>,
    region: u32,
    to: User<Rect>,
) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(found) = session.gdi.dc(dc) else {
        return false;
    };
    let whole = session.gdi.device_bounds(session, &found.lock());
    let or_whole = |rect: User<Rect>| match rect.given().map(User::read) {
        Some(Ok(rect)) => rect,
        _ => whole,
    };
    let (area, clip) = (or_whole(area), or_whole(clip).intersection(&whole));
    let uncovered = scroll_pixels(session, dc, Point { x, y }, area, clip);
    if let Some(region) = session.gdi.region(region) {
        region.set(uncovered.clone());
    }
    to.is_null() || to.write(uncovered.bounds()).is_ok()
}

pub(super) fn exclude_update(dc: u32, handle: u64) -> i32 {
    let Some(session) = session() else {
        return 0;
    };
    let Some(update) = update_region_of(session, handle as u32) else {
        return 0;
    };
    for part in update.parts() {
        crate::gdi::clipping::exclude_clip(dc, part.left, part.top, part.right, part.bottom);
    }
    1
}

pub(super) fn window_of_dc(dc: u32) -> u64 {
    draw::window_of(dc)
}

pub(super) fn control_color(parent: u64, handle: u64, dc: u32, message: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    crate::messages::send(session, parent as u32, message, dc.into(), handle)
}

pub(super) fn control_brush(handle: u64, dc: u32, message: u32) -> u64 {
    let Some(session) = session() else {
        return 0;
    };
    let above = {
        let windows = session.windows.lock();
        let Some(window) = windows.get(handle as u32) else {
            return 0;
        };
        if window.style & STYLE_CHILD != 0 {
            window.parent
        } else {
            window.owner
        }
    };
    let asked = if above == 0 { handle as u32 } else { above };
    control_color(asked.into(), handle, dc, message)
}

pub(super) fn sign_size(number: u32, to: User<[i32; 2]>) -> bool {
    crate::oem::size(number as u16).is_some_and(|(width, height)| to.write([width, height]).is_ok())
}

pub(super) fn fill(parent: u64, handle: u64, dc: u32, brush: u32) -> bool {
    const CONTROL_KINDS: u32 = 7;
    const WM_CTLCOLORMSGBOX: u32 = 0x0132;
    let Some(session) = session() else {
        return false;
    };
    let brush = if brush < CONTROL_KINDS {
        control_color(parent, handle, dc, WM_CTLCOLORMSGBOX + brush) as u32
    } else {
        brush
    };
    if let Some(canvas) = session.gdi.canvas(session, dc) {
        let fill = session.gdi.paint_of(&canvas, brush);
        let area = canvas.clip.bounds();
        canvas.fill(
            session,
            area,
            &fill,
            crate::gdi::RasterOperation::PATTERN_COPY,
        );
    }
    true
}

pub(super) fn create_caret(handle: u64, _bitmap: u64, width: i32, height: i32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    match window(session, handle) {
        Some(handle) => {
            crate::caret::create(session, handle, width, height);
            true
        }
        None => false,
    }
}

pub(super) fn destroy_caret() -> bool {
    session().is_some_and(crate::caret::destroy)
}

pub(super) fn hide_caret(handle: u64) -> bool {
    session().is_some_and(|session| crate::caret::hide(session, handle as u32))
}

pub(super) fn show_caret(handle: u64) -> bool {
    session().is_some_and(|session| crate::caret::show(session, handle as u32))
}

pub(super) fn move_caret(x: i32, y: i32) -> bool {
    session().is_some_and(|session| crate::caret::move_to(session, Point { x, y }))
}

pub(super) fn caret_position(to: User<Point>) -> bool {
    session().is_some_and(|session| to.write(session.caret.lock().position()).is_ok())
}

pub(super) fn caret_blink_time() -> u32 {
    crate::caret::BLINK_TIME
}

pub(super) fn draw_desktop(dc: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    fill_with_desktop(session, dc, None)
}

pub(super) fn draw_monitor(monitor: u64, dc: u32, area: User<Rect>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let area = area.given().and_then(|area| area.read().ok());
    monitor == u64::from(session.monitor()) && fill_with_desktop(session, dc, area)
}

fn fill_with_desktop(session: &Session, dc: u32, area: Option<Rect>) -> bool {
    const COLOR_DESKTOP: usize = 1;
    let Some(canvas) = session.gdi.canvas(session, dc) else {
        return false;
    };
    let color = from_color_ref(session.system_color(COLOR_DESKTOP));
    let area = area.map_or(canvas.clip.bounds(), |area| canvas.place(area));
    let filling = Filling::Solid(color);
    canvas.fill(session, area, &filling, RasterOperation::PATTERN_COPY);
    true
}
