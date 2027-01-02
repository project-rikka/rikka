use rikka_nt_kernel::subsystem::User;

use super::{session, window};
use crate::gdi::from_color_ref;
use crate::gdi::region::Complexity;
use crate::geometry::{Point, Rect};
use crate::paint;
use crate::position::{
    self, FRAME_CHANGED, NO_ACTIVATE, NO_MOVE, NO_ORDER, NO_REDRAW, NO_SIZE, WindowPosition,
};
use crate::session::Session;
use crate::windows::{EXTENDED_LAYERED, Sheet};

const USES_KEY: u32 = 1;
const USES_OPACITY: u32 = 2;
const COLOR_MASK: u32 = 0xff_ffff;

#[allow(clippy::too_many_arguments)]
pub(super) fn update(
    handle: u64,
    _screen_dc: u64,
    to: User<Point>,
    size: User<Point>,
    dc: u32,
    from: User<Point>,
    key: u32,
    blend: User<[u8; 4]>,
    flags: u32,
    _dirty: User<Rect>,
) -> bool {
    const HAS_ALPHA: u8 = 1;
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let read = |point: User<Point>| point.given().and_then(|point| point.read().ok());
    let (to, size, from) = (read(to), read(size), read(from).unwrap_or_default());
    let mut change = NO_ORDER | NO_ACTIVATE | NO_REDRAW;
    if to.is_none() {
        change |= NO_MOVE;
    }
    if size.is_none() {
        change |= NO_SIZE;
    }
    let (at, extent) = (to.unwrap_or_default(), size.unwrap_or_default());
    let wanted = WindowPosition {
        x: at.x,
        y: at.y,
        width: extent.x,
        height: extent.y,
        flags: change,
        ..WindowPosition::default()
    };
    position::set_untold(session, handle, wanted);
    let blend = blend.given().and_then(|blend| blend.read().ok());
    let (rect, newly_apart_in, needs_fit, is_top) = {
        let mut windows = session.windows.lock();
        let root = session.root();
        let Some(window) = windows.get_mut(handle) else {
            return false;
        };
        let mut look = window.look.clone();
        look.key = (flags & USES_KEY != 0).then(|| from_color_ref(key) & COLOR_MASK);
        if flags & USES_OPACITY != 0
            && let Some([_, _, opacity, format]) = blend
        {
            (look.opacity, look.has_alpha) = (opacity, format & HAS_ALPHA != 0);
        } else if flags & USES_KEY == 0 && dc != 0 {
            (look.opacity, look.has_alpha) = (u8::MAX, false);
        }
        let needs_fit = look != window.look || position::is_clicked_through(window);
        window.look = look;
        let is_top = window.parent == root;
        let newly_apart_in = (!is_top && !window.is_apart()).then_some(window.parent);
        if !is_top {
            window.sheet = Sheet::Given;
        }
        (window.rect, newly_apart_in, needs_fit, is_top)
    };
    if let Some(parent) = newly_apart_in {
        paint::invalidate(session, parent, rect.into(), true, true);
    }
    if needs_fit && is_top {
        position::refresh_look(session, handle);
    }
    paint::validate(session, handle, None);
    let Ok(surface) = session
        .display
        .resize_surface(handle, rect.width(), rect.height(), None)
    else {
        return false;
    };
    let Some(source) = session.gdi.canvas(session, dc) else {
        return true;
    };
    let mut surface = surface.lock();
    let source = source.surface.lock();
    let whole = Rect::from_size(from.x, from.y, rect.width(), rect.height());
    surface.take_from(&source, whole, Point::default());
    drop((surface, source));
    position::show_sheet(session, handle);
    true
}

pub(super) fn set_attributes(handle: u64, key: u32, opacity: u8, flags: u32) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let newly_apart = {
        let mut windows = session.windows.lock();
        let Some(window) = windows
            .get_mut(handle)
            .filter(|window| window.extended_style & EXTENDED_LAYERED != 0)
        else {
            return false;
        };
        let look = &mut window.look;
        look.key = (flags & USES_KEY != 0).then(|| from_color_ref(key) & COLOR_MASK);
        look.opacity = if flags & USES_OPACITY != 0 {
            opacity
        } else {
            u8::MAX
        };
        look.has_alpha = false;
        let is_newly_apart = window.parent != session.root() && !window.is_apart();
        if is_newly_apart {
            window.sheet = Sheet::Painted;
        }
        is_newly_apart.then_some((window.parent, window.rect))
    };
    if let Some((parent, rect)) = newly_apart {
        if !position::size_sheet(session, handle, rect) {
            return false;
        }
        paint::invalidate(session, parent, rect.into(), true, true);
        paint::invalidate(session, handle, rect.into(), true, true);
    }
    position::refresh_look(session, handle);
    true
}

pub(super) fn attributes(handle: u64, key: User<u32>, opacity: User<u8>, flags: User<u32>) -> bool {
    let look = session().and_then(|session| {
        let windows = session.windows.lock();
        let window = windows.get(handle as u32)?;
        (window.extended_style & EXTENDED_LAYERED != 0).then(|| window.look.clone())
    });
    let Some(look) = look else {
        return false;
    };
    let mut used = 0;
    if look.key.is_some() {
        used |= USES_KEY;
    }
    if look.opacity != u8::MAX {
        used |= USES_OPACITY;
    }
    let color = from_color_ref(look.key.unwrap_or_default()) & COLOR_MASK;
    let written = [
        key.given().map(|key| key.write(color)),
        opacity.given().map(|to| to.write(look.opacity)),
        flags.given().map(|flags| flags.write(used)),
    ];
    written.into_iter().flatten().all(|written| written.is_ok())
}

fn frame_changed(session: &Session, handle: u32, redraws: bool) {
    let mut flags = NO_MOVE | NO_SIZE | NO_ORDER | NO_ACTIVATE | FRAME_CHANGED;
    if !redraws {
        flags |= NO_REDRAW;
    }
    let unmoved = WindowPosition {
        flags,
        ..WindowPosition::default()
    };
    position::set(session, handle, unmoved, None);
}

pub(super) fn set_region(handle: u64, region: u32, redraws: bool) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(handle) = window(session, handle) else {
        return false;
    };
    let shape = match region {
        0 => None,
        region => match session.gdi.region(region) {
            Some(region) => Some(region.get()),
            None => return false,
        },
    };
    session.gdi.remove(region);
    let shown = shape
        .is_some()
        .then(|| session.gdi.shared_region())
        .flatten();
    let before = {
        let mut windows = session.windows.lock();
        let before = windows.get_mut(handle).and_then(|window| {
            window.look.region = shape;
            std::mem::replace(&mut window.shown_shape, shown)
        });
        windows.publish(&session.desktop, handle);
        before
    };
    if let Some((shape, _)) = before {
        session.gdi.remove(shape);
    }
    position::refresh_look(session, handle);
    frame_changed(session, handle, redraws);
    true
}

pub(super) fn region(handle: u64, to: u32, _is_exact: u32) -> i32 {
    let found = session().and_then(|session| {
        let shape = session
            .windows
            .lock()
            .get(handle as u32)?
            .look
            .region
            .clone()?;
        Some(session.gdi.region(to)?.set(shape))
    });
    found.unwrap_or(Complexity::Error) as i32
}
