use rikka_nt_abi::NtStatus;
use rikka_nt_kernel::subsystem::User;
use rikka_vector::Transform;

use super::clipping::origin_on_screen;
use super::dc::{Target, attributes};
use super::figures::Numbers;
use super::region::Complexity;
use super::shapes::Turn;
use super::surface::{from_color_ref, to_color_ref};
use super::table::{COOKIE, GdiObject, Kind};
use super::{gdi, session};
use crate::geometry::{Point, Rect};
use crate::session::Session;

pub(crate) fn start() -> u64 {
    COOKIE
}

mod bounds {
    pub(super) const RESET: u32 = 1;
    pub(super) const ACCUMULATE: u32 = 2;
    pub(super) const SET: u32 = RESET | ACCUMULATE;
    pub(super) const ENABLE: u32 = 4;
    pub(super) const DISABLE: u32 = 8;
    pub(super) const OF_DEVICE: u32 = 0x8000;
}

pub(crate) fn set_bounds(dc: u32, area: User<Rect>, flags: u32) -> u32 {
    let Some(dc) = gdi().and_then(|gdi| gdi.dc(dc)) else {
        return 0;
    };
    let mut dc = dc.lock();
    let before = dc.drawn;
    if flags & bounds::RESET != 0 {
        dc.drawn.bounds = Rect::default();
    }
    if flags & bounds::ACCUMULATE != 0
        && let Some(Ok(area)) = area.given().map(User::read)
    {
        let area = dc.drawing().map(|own| own.rect_to_device(area));
        dc.drawn.bounds = dc.drawn.bounds.union(&area.unwrap_or_default());
    }
    if flags & bounds::ENABLE != 0 {
        dc.drawn.is_followed = true;
    } else if flags & bounds::DISABLE != 0 {
        dc.drawn.is_followed = false;
    }
    let is_empty = before.bounds.is_empty();
    let state = if before.is_followed {
        bounds::ENABLE
    } else {
        bounds::DISABLE
    };
    state | if is_empty { bounds::RESET } else { bounds::SET }
}

pub(crate) fn bounds(dc: u32, to: User<Rect>, flags: u32) -> u32 {
    let Some(dc) = gdi().and_then(|gdi| gdi.dc(dc)) else {
        return 0;
    };
    let mut dc = dc.lock();
    let drawn = dc.drawn.bounds;
    let told = if flags & bounds::OF_DEVICE != 0 {
        drawn
    } else {
        let own = dc.drawing().map(|own| own.rect_to_logical(drawn));
        own.unwrap_or_default()
    };
    if to.write(told).is_err() {
        return 0;
    }
    if flags & bounds::RESET != 0 {
        dc.drawn.bounds = Rect::default();
    }
    if drawn.is_empty() {
        bounds::RESET
    } else {
        bounds::SET
    }
}

pub(crate) fn accept() -> bool {
    true
}

pub(crate) fn surface_scale(_handle: u32) -> u32 {
    1
}

pub(crate) fn create_compatible_dc(_dc: u32) -> u32 {
    gdi()
        .and_then(|gdi| gdi.create_dc(Target::Memory, None).ok())
        .unwrap_or_default()
}

pub(crate) fn open_dc() -> u32 {
    gdi()
        .and_then(|gdi| gdi.create_dc(Target::Screen, None).ok())
        .unwrap_or_default()
}

pub(crate) fn delete_object(handle: u32) -> bool {
    super::printing::close(handle);
    session().is_some_and(|session| session.is_own_dc(handle) || session.gdi.remove(handle))
}

pub(crate) fn select_bitmap(dc: u32, bitmap: u32) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let (Some(dc), Some(GdiObject::Bitmap(_))) = (gdi.dc(dc), gdi.get(bitmap)) else {
        return 0;
    };
    let mut dc = dc.lock();
    if dc.target != Target::Memory {
        return 0;
    }
    let before = std::mem::replace(&mut dc.bitmap, bitmap);
    gdi.note_bitmap(&dc);
    before
}

pub(crate) fn dc_of_bitmap(bitmap: u32) -> u32 {
    gdi().map_or(0, |gdi| gdi.dc_with(bitmap))
}

pub(crate) fn select_palette(dc: u32, palette: u32, _is_background: bool) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let (Some(dc), Some(GdiObject::Palette(_))) = (gdi.dc(dc), gdi.get(palette)) else {
        return 0;
    };
    std::mem::replace(&mut dc.lock().settings.palette, palette)
}

fn select(dc: u32, handle: u32, field: usize, kind: fn(&GdiObject) -> bool) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let (Some(dc), Some(object)) = (gdi.dc(dc), gdi.get(handle)) else {
        return 0;
    };
    if !kind(&object) {
        return 0;
    }
    let at = User::<u64>::new(dc.lock().attributes + field as u64);
    let before = at.read().unwrap_or_default();
    let _ = at.write(handle.into());
    before as u32
}

pub(crate) fn select_font(dc: u32, font: u32) -> u32 {
    let Some(gdi) = gdi() else {
        return 0;
    };
    let (Some(dc), Some(GdiObject::Font(_))) = (gdi.dc(dc), gdi.get(font)) else {
        return 0;
    };
    let mut dc = dc.lock();
    let at = User::<u64>::new(dc.attributes + attributes::FONT as u64);
    let _ = at.write(font.into());
    let _ = dc.forget_charset();
    std::mem::replace(&mut dc.font, font)
}

pub(crate) fn select_brush(dc: u32, brush: u32) -> u32 {
    select(dc, brush, attributes::BRUSH, |object| {
        matches!(object, GdiObject::Brush(_))
    })
}

pub(crate) fn select_pen(dc: u32, pen: u32) -> u32 {
    select(dc, pen, attributes::PEN, |object| {
        matches!(object, GdiObject::Pen(_))
    })
}

pub(crate) fn dc_object(dc: u32, kind: u32) -> u32 {
    let Some(found) = gdi().and_then(|gdi| gdi.dc(dc)) else {
        return 0;
    };
    let found = found.lock();
    let field = |offset: usize| {
        User::<u64>::new(found.attributes + offset as u64)
            .read()
            .unwrap_or_default() as u32
    };
    match kind >> 16 {
        kind if kind == Kind::Bitmap as u32 => found.bitmap,
        kind if kind == Kind::Font as u32 => field(attributes::FONT),
        kind if kind == Kind::Brush as u32 => field(attributes::BRUSH),
        kind if kind == Kind::Pen as u32 => field(attributes::PEN),
        kind if kind == Kind::Palette as u32 => found.settings.palette,
        _ => 0,
    }
}

pub(crate) fn save(dc: u32) -> i32 {
    gdi().map_or(0, |gdi| gdi.save(dc))
}

pub(crate) fn restore(dc: u32, level: i32) -> bool {
    gdi().is_some_and(|gdi| gdi.restore(dc, level))
}

const DWORD_IS_MEMORY: u32 = 7;
const DWORD_MAP_MODE: u32 = 8;
const DWORD_ARC_DIRECTION: u32 = 4;

pub(crate) fn handle_entry(handle: u32, to: User<[u64; 3]>) -> u64 {
    let copy = || to.write(gdi().ok_or(NtStatus::INVALID_HANDLE)?.entry(handle));
    copy().map_or_else(|status| status.0.into(), |()| 0)
}

pub(crate) fn dc_word(dc: u32, index: u32, to: User<u32>) -> bool {
    let Some(found) = gdi().and_then(|gdi| gdi.dc(dc)) else {
        return false;
    };
    let found = found.lock();
    let field = |offset: usize| {
        User::<u32>::new(found.attributes + offset as u64)
            .read()
            .unwrap_or_default()
    };
    let value = match index {
        DWORD_IS_MEMORY => (found.target == Target::Memory).into(),
        DWORD_MAP_MODE => field(attributes::MAP_MODE),
        DWORD_ARC_DIRECTION => direction_of(found.settings.turn),
        9 => field(attributes::TEXT_EXTRA),
        _ => 0,
    };
    to.write(value).is_ok()
}

fn direction_of(turn: Turn) -> u32 {
    match turn {
        Turn::CounterClockwise => 1,
        Turn::Clockwise => 2,
    }
}

fn set_arc_direction(session: &Session, dc: u32, direction: u32, to: User<u32>) -> bool {
    let wanted = [Turn::CounterClockwise, Turn::Clockwise]
        .into_iter()
        .find(|turn| direction_of(*turn) == direction);
    let (Some(dc), Some(wanted)) = (session.gdi.dc(dc), wanted) else {
        return false;
    };
    let before = std::mem::replace(&mut dc.lock().settings.turn, wanted);
    to.is_null() || to.write(direction_of(before)).is_ok()
}

pub(crate) fn set_miter_limit(dc: u32, limit: u32, to: User<f32>) -> bool {
    let limit = f32::from_bits(limit);
    let Some(dc) = gdi().and_then(|gdi| gdi.dc(dc)).filter(|_| limit >= 1.0) else {
        return false;
    };
    let before = std::mem::replace(&mut dc.lock().settings.miter_limit, limit);
    to.is_null() || to.write(before).is_ok()
}

pub(crate) fn miter_limit(dc: u32, to: User<f32>) -> bool {
    let dc = gdi().and_then(|gdi| gdi.dc(dc));
    dc.is_some_and(|dc| to.write(dc.lock().settings.miter_limit).is_ok())
}

pub(crate) fn set_text_scale(dc: u32, x: u32, y: u32) -> bool {
    let scale = |bits: u32| match f32::from_bits(bits).abs() {
        0.0 => 1.0,
        scale => scale,
    };
    let (x, y) = (scale(x), scale(y));
    let dc = gdi().and_then(|gdi| gdi.dc(dc));
    dc.filter(|_| x.is_finite() && y.is_finite())
        .map(|dc| dc.lock().settings.text_scale = (x, y))
        .is_some()
}

pub(crate) fn change_world(dc: u32, given: User<Numbers>, mode: u32) -> bool {
    const RESETS: u32 = 1;
    const GOES_FIRST: u32 = 2;
    const GOES_LAST: u32 = 3;
    const REPLACES: u32 = 4;
    let Some(dc) = gdi().and_then(|gdi| gdi.dc(dc)) else {
        return false;
    };
    let mut dc = dc.lock();
    let world = dc.settings.world;
    if mode == RESETS {
        dc.settings.world = Transform::IDENTITY;
        return true;
    }
    let Ok(given) = given.read().map(Transform::from) else {
        return false;
    };
    let changed = match mode {
        GOES_FIRST => given.then(world),
        GOES_LAST => world.then(given),
        REPLACES => given,
        _ => return false,
    };
    if !changed.is_finite() || changed.determinant() == 0.0 {
        return false;
    }
    dc.settings.world = changed;
    true
}

pub(crate) fn combine_transforms(
    to: User<Numbers>,
    first: User<Numbers>,
    second: User<Numbers>,
) -> bool {
    let (Ok(first), Ok(second)) = (first.read(), second.read()) else {
        return false;
    };
    let both = Transform::from(first).then(second.into());
    to.write(both.into()).is_ok()
}

fn scale_extent(dc: u32, offset: usize, (x, y): ((i32, i32), (i32, i32)), to: User<Point>) -> bool {
    let Some(address) = gdi()
        .and_then(|gdi| gdi.dc(dc))
        .map(|dc| dc.lock().attributes)
    else {
        return false;
    };
    let at = User::<Point>::new(address + offset as u64);
    let before = at.read().unwrap_or_default();
    let scaled = |value: i32, (by, over): (i32, i32)| {
        i64::from(value)
            .checked_mul(by.into())
            .and_then(|value| value.checked_div(over.into()))
            .map(|value| value as i32)
    };
    let (Some(x), Some(y)) = (scaled(before.x, x), scaled(before.y, y)) else {
        return false;
    };
    let is_set = x != 0 && y != 0 && at.write(Point { x, y }).is_ok();
    is_set && (to.is_null() || to.write(before).is_ok())
}

pub(crate) fn scale_viewport(
    dc: u32,
    x: i32,
    over_x: i32,
    y: i32,
    over_y: i32,
    to: User<Point>,
) -> bool {
    let by = ((x, over_x), (y, over_y));
    scale_extent(dc, attributes::VIEWPORT_EXTENT, by, to)
}

pub(crate) fn scale_window(
    dc: u32,
    x: i32,
    over_x: i32,
    y: i32,
    over_y: i32,
    to: User<Point>,
) -> bool {
    let by = ((x, over_x), (y, over_y));
    scale_extent(dc, attributes::WINDOW_EXTENT, by, to)
}

pub(crate) fn device_width(dc: u32) -> i32 {
    session().map_or(0, |session| {
        let dc = session.gdi.dc(dc);
        dc.map_or(0, |dc| {
            let dc = dc.lock();
            session.gdi.device_bounds(session, &dc).width()
        })
    })
}

fn set_map_mode(session: &Session, attributes_at: u64, mode: u32) -> Option<()> {
    const TEXT: u32 = 1;
    const ISOTROPIC: u32 = 7;
    const ANISOTROPIC: u32 = 8;
    const UNITS_PER_INCH: [i32; 5] = [254, 2540, 100, 1000, 1440];
    let field = |offset: usize| User::<Point>::new(attributes_at + offset as u64);
    let screen = session.screen();
    let (window, port) = match mode {
        TEXT => (Point { x: 1, y: 1 }, Point { x: 1, y: 1 }),
        2..=6 => {
            let units = UNITS_PER_INCH[mode as usize - 2];
            let window = Point { x: units, y: units };
            (window, Point { x: 96, y: -96 })
        }
        ISOTROPIC => {
            let window = Point {
                x: screen.width() * 2540 / 960,
                y: screen.height() * 2540 / 960,
            };
            let port = Point {
                x: screen.width(),
                y: -screen.height(),
            };
            (window, port)
        }
        ANISOTROPIC => {
            User::new(attributes_at + attributes::MAP_MODE as u64)
                .write(mode)
                .ok()?;
            return Some(());
        }
        _ => return None,
    };
    User::new(attributes_at + attributes::MAP_MODE as u64)
        .write(mode)
        .ok()?;
    field(attributes::WINDOW_EXTENT).write(window).ok()?;
    field(attributes::VIEWPORT_EXTENT).write(port).ok()
}

pub(crate) fn exchange_dc_word(dc: u32, index: u32, value: u32, to: User<u32>) -> bool {
    const SET_MAP_MODE: u32 = 8;
    const SET_TEXT_ALIGNMENT: u32 = 3;
    const SET_TEXT_EXTRA: u32 = 5;
    const SET_ARC_DIRECTION: u32 = 9;
    let Some(session) = session() else {
        return false;
    };
    if index == SET_ARC_DIRECTION {
        return set_arc_direction(session, dc, value, to);
    }
    let Some(address) = session.gdi.dc(dc).map(|dc| dc.lock().attributes) else {
        return false;
    };
    let offset = match index {
        SET_MAP_MODE => attributes::MAP_MODE,
        SET_TEXT_ALIGNMENT => attributes::TEXT_ALIGNMENT,
        SET_TEXT_EXTRA => attributes::TEXT_EXTRA,
        index => {
            tracing::debug!(index, "unknown device context setting");
            return to.is_null() || to.write(0).is_ok();
        }
    };
    let at = User::<u32>::new(address + offset as u64);
    let before = at.read().unwrap_or_default();
    let is_set = if index == SET_MAP_MODE {
        set_map_mode(session, address, value).is_some()
    } else {
        at.write(value).is_ok()
    };
    is_set && (to.is_null() || to.write(before).is_ok())
}

pub(crate) fn dc_point(dc: u32, index: u32, to: User<Point>) -> bool {
    let Some(session) = session() else {
        return false;
    };
    let Some(address) = session.gdi.dc(dc).map(|dc| dc.lock().attributes) else {
        return false;
    };
    let field = |offset: usize| {
        User::<Point>::new(address + offset as u64)
            .read()
            .unwrap_or_default()
    };
    let value = match index {
        1 => field(attributes::VIEWPORT_EXTENT),
        2 => field(attributes::WINDOW_EXTENT),
        3 => field(attributes::VIEWPORT_ORIGIN),
        4 => field(attributes::WINDOW_ORIGIN),
        6 => origin_on_screen(session, dc),
        _ => Point::default(),
    };
    to.write(value).is_ok()
}

pub(crate) fn set_brush_origin(dc: u32, x: i32, y: i32, to: User<Point>) -> bool {
    let Some(address) = gdi()
        .and_then(|gdi| gdi.dc(dc))
        .map(|dc| dc.lock().attributes)
    else {
        return false;
    };
    let at = User::<Point>::new(address + attributes::BRUSH_ORIGIN as u64);
    let before = at.read().unwrap_or_default();
    at.write(Point { x, y }).is_ok() && (to.is_null() || to.write(before).is_ok())
}

pub(crate) fn nearest_color(_dc: u32, color: u32) -> u32 {
    to_color_ref(from_color_ref(color))
}

pub(crate) fn transform_points(
    dc: u32,
    from: User<Point>,
    to: User<Point>,
    count: i32,
    mode: u32,
) -> bool {
    const TO_DEVICE: u32 = 3;
    let Some(attributes) = gdi().and_then(|gdi| gdi.attributes(dc)) else {
        return false;
    };
    (0..count.max(0) as usize).all(|index| {
        let Ok(point) = from.at(index).read() else {
            return false;
        };
        let mapped = if mode & TO_DEVICE == 0 {
            attributes.to_logical(point)
        } else {
            attributes.to_device(point)
        };
        to.at(index).write(mapped).is_ok()
    })
}

pub(crate) fn transform(dc: u32, which: u32, to: User<Numbers>) -> bool {
    const WORLD_TO_PAGE: u32 = 0x203;
    const PAGE_TO_DEVICE: u32 = 0x304;
    const DEVICE_TO_WORLD: u32 = 0x402;
    let Some(drawing) = gdi().and_then(|gdi| gdi.attributes(dc)) else {
        return false;
    };
    let way = match which {
        WORLD_TO_PAGE => Some(drawing.world()),
        PAGE_TO_DEVICE => Some(drawing.page()),
        DEVICE_TO_WORLD => drawing.device().inverse(),
        _ => Some(drawing.device()),
    };
    way.is_some_and(|way| to.write(way.into()).is_ok())
}

pub(crate) fn create_metafile_dc(_dc: u32) -> u32 {
    gdi()
        .and_then(|gdi| gdi.create_attended_dc(Target::Recording).ok())
        .unwrap_or_default()
}

pub(crate) fn convert_metafile_rect(_dc: u32, rect: User<Rect>) -> i32 {
    let Ok(given) = rect.read().map(|rect| rect.normalized()) else {
        return Complexity::Error as i32;
    };
    if given.is_empty() {
        return Complexity::Empty as i32;
    }
    let inclusive = Rect::new(given.left, given.top, given.right - 1, given.bottom - 1);
    match rect.write(inclusive) {
        Ok(()) => Complexity::Simple as i32,
        Err(_) => Complexity::Error as i32,
    }
}

pub(crate) fn set_layout(_dc: u32, _width: i32, _layout: u32) -> u32 {
    0
}

pub(crate) fn create_client_object(kind: u32) -> u32 {
    const KIND_SHIFT: u32 = 16;
    let kinds = [Kind::Metafile, Kind::EnhancedMetafile, Kind::MetafileDc];
    let known = kinds
        .into_iter()
        .find(|known| kind >> KIND_SHIFT == *known as u32);
    let Some(kind) = known else {
        tracing::debug!(kind, "unknown client object");
        return 0;
    };
    gdi().map_or(0, |gdi| gdi.insert(GdiObject::Client(kind), 0))
}
