use std::sync::Arc;

use rikka_nt_abi::{NtStatus, Plain};
use rikka_nt_kernel::subsystem::{User, copy_in};
use rikka_nt_measures::color::Adjustment;
use rikka_nt_shared::Mutex;
use rikka_types::Point as Spot;
use rikka_vector::{Path, Transform};

use super::font::{Font, Wanted, fonts};
use super::shapes::{Turn, spot};
use super::shown::{PartKind, ShownPart};
use super::surface::{Format, Paint, RasterOperation, Surface, from_color_ref};
use super::table::{
    Brush, Gdi, GdiObject, Pen, STOCK_BLACK_PEN, STOCK_COLOR_SPACE, STOCK_DEFAULT_BITMAP,
    STOCK_DEFAULT_PALETTE, STOCK_SYSTEM_FONT, STOCK_WHITE_BRUSH,
};
use crate::geometry::{Point, Rect, Region};
use crate::position;
use crate::session::Session;
use crate::threads;
use crate::windows::Area;

pub(crate) mod attributes {
    pub(crate) const LEN: usize = 0x400;
    pub(crate) const FLAGS: usize = 0x00;
    pub(crate) const HAS_SECTION: u32 = 1;
    pub(crate) const CHARSET: usize = 0x04;
    pub(crate) const COLOR_SPACE: usize = 0x10;
    pub(crate) const MAP_MODE: usize = 0x68;
    pub(crate) const SCALE: usize = 0x88;
    pub(crate) const CHANGES: usize = 0x98;
    pub(crate) const CHARSET_CHANGED: u32 = 0x10;
    pub(crate) const BRUSH: usize = 0xa0;
    pub(crate) const PEN: usize = 0xa8;
    pub(crate) const BACKGROUND: usize = 0xb0;
    pub(crate) const TEXT_COLOR: usize = 0xb8;
    pub(crate) const BRUSH_COLOR: usize = 0xc0;
    pub(crate) const PEN_COLOR: usize = 0xc8;
    pub(crate) const GRAPHICS_MODE: usize = 0xd0;
    pub(crate) const DRAW_MODE: usize = 0xd4;
    pub(crate) const BACKGROUND_MODE: usize = 0xd5;
    pub(crate) const FILL_MODE: usize = 0xd6;
    pub(crate) const STRETCH_MODE: usize = 0xd7;
    pub(crate) const POSITION: usize = 0xd8;
    pub(crate) const LOGICAL_MODES: usize = 0xe0;
    pub(crate) const TEXT_ALIGNMENT: usize = 0x114;
    pub(crate) const TEXT_EXTRA: usize = 0x118;
    pub(crate) const BREAK_EXTRA: usize = 0x11c;
    pub(crate) const BREAK_COUNT: usize = 0x120;
    pub(crate) const FONT: usize = 0x128;
    pub(crate) const WINDOW_ORIGIN: usize = 0x134;
    pub(crate) const WINDOW_EXTENT: usize = 0x13c;
    pub(crate) const VIEWPORT_ORIGIN: usize = 0x144;
    pub(crate) const VIEWPORT_EXTENT: usize = 0x14c;
    pub(crate) const WAYS: usize = 0x154;
    pub(crate) const WAYS_CHANGED: u32 = 0xe000;
    pub(crate) const BRUSH_ORIGIN: usize = 0x158;
}

const DRAW_COPY_PEN: u8 = 13;
const BACKGROUND_OPAQUE: u8 = 2;
const MAP_TEXT: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Memory,
    Window { handle: u32, area: Area },
    Screen,
    Page { width: i32, height: i32 },
    Recording,
}

#[derive(Clone, Debug)]
struct Saved {
    attributes: Vec<u8>,
    clip: Option<Region>,
    bitmap: u32,
    settings: Settings,
}

#[derive(Clone, Debug)]
pub(crate) struct Settings {
    pub(crate) world: Transform,
    pub(crate) path: Trace,
    pub(crate) palette: u32,
    pub(crate) miter_limit: f32,
    pub(crate) turn: Turn,
    pub(crate) adjustment: Adjustment,
    pub(crate) color_space: u32,
}

#[derive(Clone, Debug, Default)]
pub(crate) enum Trace {
    #[default]
    None,
    Open(Path),
    Closed(Path),
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Drawn {
    pub(crate) is_followed: bool,
    pub(crate) bounds: Rect,
}

#[derive(Debug)]
pub(crate) struct Dc {
    pub(crate) target: Target,
    pub(crate) attributes: u64,
    pub(crate) bitmap: u32,
    pub(crate) font: u32,
    pub(crate) clip: Option<Region>,
    pub(crate) limit: Option<Region>,
    pub(crate) settings: Settings,
    saved: Vec<Saved>,
    pub(crate) drawn: Drawn,
    _shown: ShownPart,
}

impl Dc {
    pub(crate) fn drawing(&self) -> Result<Attributes, NtStatus> {
        Attributes::read(self.attributes, &self.settings)
    }

    pub(super) fn forget_charset(&self) -> Result<(), NtStatus> {
        let changes: User<u32> = field(self.attributes, attributes::CHANGES);
        changes.write(changes.read()? | attributes::CHARSET_CHANGED)
    }

    pub(super) fn keep_charset(&self, charset: u32) -> Result<(), NtStatus> {
        field(self.attributes, attributes::CHARSET).write(charset)?;
        let changes: User<u32> = field(self.attributes, attributes::CHANGES);
        changes.write(changes.read()? & !attributes::CHARSET_CHANGED)
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Attributes {
    world: Transform,
    pub(crate) address: u64,
    pub(crate) text: u32,
    pub(crate) background: u32,
    pub(crate) is_opaque: bool,
    pub(crate) draw_mode: u8,
    pub(crate) fill_mode: u8,
    pub(crate) alignment: u32,
    pub(crate) text_extra: i32,
    pub(crate) justification: (i32, i32),
    pub(crate) position: Point,
    window_origin: Point,
    window_extent: Point,
    viewport_origin: Point,
    viewport_extent: Point,
}

fn field<T: Plain>(address: u64, offset: usize) -> User<T> {
    User::new(address + offset as u64)
}

pub(super) fn rounded(at: Spot) -> Point {
    Point {
        x: at.x.round() as i32,
        y: at.y.round() as i32,
    }
}

pub(super) fn corners(rect: Rect) -> [Point; 4] {
    [
        (rect.left, rect.top),
        (rect.right, rect.top),
        (rect.right, rect.bottom),
        (rect.left, rect.bottom),
    ]
    .map(|(x, y)| Point { x, y })
}

fn bounds_of(points: [Point; 4]) -> Rect {
    let (x, y) = (points.map(|point| point.x), points.map(|point| point.y));
    let least = |values: [i32; 4]| values.into_iter().min().unwrap_or_default();
    let most = |values: [i32; 4]| values.into_iter().max().unwrap_or_default();
    Rect::new(least(x), least(y), most(x), most(y))
}

impl Attributes {
    fn read(address: u64, settings: &Settings) -> Result<Self, NtStatus> {
        const FIRST: usize = attributes::BACKGROUND;
        const LEN: usize = attributes::WAYS - FIRST;
        let mut bytes = [0; LEN];
        copy_in(address + FIRST as u64, &mut bytes)?;
        let word = |offset: usize| {
            let at = offset - FIRST;
            let word = bytes.get(at..).and_then(|rest| rest.first_chunk());
            word.map_or(0, |word| u32::from_le_bytes(*word))
        };
        let number = |offset: usize| word(offset) as i32;
        let point = |offset: usize| Point {
            x: number(offset),
            y: number(offset + size_of::<i32>()),
        };
        Ok(Self {
            world: settings.world,
            address,
            text: from_color_ref(word(attributes::TEXT_COLOR)),
            background: from_color_ref(word(attributes::BACKGROUND)),
            is_opaque: bytes[attributes::BACKGROUND_MODE - FIRST] == BACKGROUND_OPAQUE,
            draw_mode: bytes[attributes::DRAW_MODE - FIRST],
            fill_mode: bytes[attributes::FILL_MODE - FIRST],
            alignment: word(attributes::TEXT_ALIGNMENT),
            text_extra: number(attributes::TEXT_EXTRA),
            justification: (
                number(attributes::BREAK_EXTRA),
                number(attributes::BREAK_COUNT),
            ),
            position: point(attributes::POSITION),
            window_origin: point(attributes::WINDOW_ORIGIN),
            window_extent: point(attributes::WINDOW_EXTENT),
            viewport_origin: point(attributes::VIEWPORT_ORIGIN),
            viewport_extent: point(attributes::VIEWPORT_EXTENT),
        })
    }

    pub(crate) fn set_position(&self, position: Point) -> Result<(), NtStatus> {
        field(self.address, attributes::POSITION).write(position)
    }

    pub(crate) fn page(&self) -> Transform {
        let (x, y) = self.scale();
        Transform::new(
            x,
            0.0,
            0.0,
            y,
            self.viewport_origin.x as f32 - self.window_origin.x as f32 * x,
            self.viewport_origin.y as f32 - self.window_origin.y as f32 * y,
        )
    }

    pub(crate) fn world(&self) -> Transform {
        self.world
    }

    pub(crate) fn device(&self) -> Transform {
        self.world.then(self.page())
    }

    pub(crate) fn is_turned(&self) -> bool {
        self.world.xy != 0.0 || self.world.yx != 0.0
    }

    pub(crate) fn length(&self, len: f32) -> f32 {
        len * self.device().determinant().abs().sqrt()
    }

    pub(crate) fn text_scale(&self) -> (f32, f32) {
        let device = self.device();
        let along = |x: f32, y: f32| if y == 0.0 { x.abs() } else { x.hypot(y) };
        (along(device.xx, device.yx), along(device.xy, device.yy))
    }

    pub(crate) fn to_device(self, point: Point) -> Point {
        if !self.world.is_identity() {
            return rounded(self.device().apply(spot(point)));
        }
        let map = |value: i32, origin: i32, extent: i32, port: i32, port_extent: i32| {
            if extent == port_extent || extent == 0 {
                value.wrapping_sub(origin).wrapping_add(port)
            } else {
                let scaled = i64::from(value - origin) * i64::from(port_extent);
                (scaled as f64 / f64::from(extent)).round() as i32 + port
            }
        };
        Point {
            x: map(
                point.x,
                self.window_origin.x,
                self.window_extent.x,
                self.viewport_origin.x,
                self.viewport_extent.x,
            ),
            y: map(
                point.y,
                self.window_origin.y,
                self.window_extent.y,
                self.viewport_origin.y,
                self.viewport_extent.y,
            ),
        }
    }

    pub(crate) fn rect_to_device(self, rect: Rect) -> Rect {
        if self.is_turned() {
            return bounds_of(corners(rect).map(|corner| self.to_device(corner)));
        }
        let first = self.to_device(rect.origin());
        let last = self.to_device(Point {
            x: rect.right,
            y: rect.bottom,
        });
        Rect::new(first.x, first.y, last.x, last.y).normalized()
    }

    pub(crate) fn scale(&self) -> (f32, f32) {
        let ratio = |port: i32, window: i32| {
            if window == 0 {
                1.0
            } else {
                port as f32 / window as f32
            }
        };
        (
            ratio(self.viewport_extent.x, self.window_extent.x),
            ratio(self.viewport_extent.y, self.window_extent.y),
        )
    }

    pub(crate) fn to_logical(self, point: Point) -> Point {
        if !self.world.is_identity() {
            let way = self.device().inverse();
            return way.map_or(point, |way| rounded(way.apply(spot(point))));
        }
        let (x, y) = self.scale();
        let map = |value: i32, port: i32, scale: f32, origin: i32| {
            let moved = value.wrapping_sub(port);
            let scaled = if scale == 1.0 || scale == 0.0 {
                moved
            } else {
                (moved as f32 / scale).round() as i32
            };
            scaled.wrapping_add(origin)
        };
        Point {
            x: map(point.x, self.viewport_origin.x, x, self.window_origin.x),
            y: map(point.y, self.viewport_origin.y, y, self.window_origin.y),
        }
    }

    pub(crate) fn rect_to_logical(self, rect: Rect) -> Rect {
        if self.is_turned() {
            return bounds_of(corners(rect).map(|corner| self.to_logical(corner)));
        }
        let first = self.to_logical(rect.origin());
        let last = self.to_logical(Point {
            x: rect.right,
            y: rect.bottom,
        });
        Rect::new(first.x, first.y, last.x, last.y).normalized()
    }

    pub(crate) fn smooths_pictures(&self) -> bool {
        const HALFTONE: u8 = 4;
        let mode = field::<u8>(self.address, attributes::STRETCH_MODE).read();
        mode == Ok(HALFTONE)
    }

    pub(crate) fn operation(&self) -> RasterOperation {
        const PATTERN: u8 = 0xf0;
        const DESTINATION: u8 = 0xaa;
        let (pattern, below) = (PATTERN, DESTINATION);
        RasterOperation(match self.draw_mode {
            1 => 0x00,
            2 => !(pattern | below),
            3 => !pattern & below,
            4 => !pattern,
            5 => pattern & !below,
            6 => !below,
            7 => pattern ^ below,
            8 => !(pattern & below),
            9 => pattern & below,
            10 => !(pattern ^ below),
            11 => below,
            12 => !pattern | below,
            14 => pattern | !below,
            15 => pattern | below,
            16 => 0xff,
            _ => pattern,
        })
    }
}

#[derive(Clone, Copy, Debug)]
struct OnScreen {
    top: u32,
    apart_at: Option<Point>,
}

#[derive(Debug)]
pub(crate) struct Canvas {
    pub(crate) surface: Arc<Mutex<Surface>>,
    pub(crate) origin: Point,
    pub(crate) clip: Region,
    pub(crate) attributes: Attributes,
    pub(crate) miter_limit: f32,
    on_screen: Option<OnScreen>,
    newly_painted: Option<u32>,
    follower: Option<Arc<Mutex<Dc>>>,
}

impl Canvas {
    pub(crate) fn place(&self, rect: Rect) -> Rect {
        self.attributes.rect_to_device(rect).offset(self.origin)
    }

    pub(crate) fn place_point(&self, point: Point) -> Point {
        let point = self.attributes.to_device(point);
        Point {
            x: point.x + self.origin.x,
            y: point.y + self.origin.y,
        }
    }

    pub(crate) fn touched(&self, session: &Session, area: Rect) {
        if let Some(follower) = &self.follower {
            let area = area.intersection(&self.clip.bounds());
            let mut dc = follower.lock();
            dc.drawn.bounds = dc.drawn.bounds.union(&area.offset(self.origin.negated()));
        }
        if let Some(OnScreen { top, apart_at }) = self.on_screen {
            let area = area.intersection(&self.clip.bounds());
            session
                .display
                .damage(top, area.offset(apart_at.unwrap_or_default()));
            if let Some(window) = self.newly_painted
                && !area.is_empty()
            {
                position::note_painted(session, window);
            }
            if let Ok(thread) = threads::current(session) {
                thread.queue.record.must_ask();
            }
        }
    }

    pub(super) fn replaced(&self, session: &Session, area: Rect, operation: RasterOperation) {
        if let Some(OnScreen {
            top,
            apart_at: None,
        }) = self.on_screen
            && !operation.uses_destination()
        {
            session.display.paint_over(top, &area, &self.clip);
        }
        self.touched(session, area);
    }

    pub(crate) fn fill(
        &self,
        session: &Session,
        area: Rect,
        paint: &Paint,
        operation: RasterOperation,
    ) {
        if *paint == Paint::None && operation.uses_pattern() {
            return;
        }
        self.lay(area, paint, operation);
        if !operation.uses_pattern() || paint.is_everywhere() {
            self.replaced(session, area, operation);
        } else {
            self.touched(session, area);
        }
    }

    pub(super) fn lay(&self, area: Rect, paint: &Paint, operation: RasterOperation) {
        let mut surface = self.surface.lock();
        surface.fill(&area, &self.clip, paint, operation);
    }
}

impl Canvas {
    pub(crate) fn compose(
        &self,
        session: &Session,
        area: Rect,
        pixels: &[u32],
        width: i32,
        height: i32,
    ) {
        self.combine(session, area, (width, height), |index, below| {
            let above = pixels[index].to_le_bytes();
            let cover = 255 - u32::from(above[3]);
            if cover == 255 {
                return below;
            }
            let below = below.to_le_bytes();
            let mix = |index: usize| {
                let below = (u32::from(below[index]) * cover + 127) / 255;
                (u32::from(above[index]) + below).min(255) as u8
            };
            u32::from_le_bytes([mix(0), mix(1), mix(2), mix(3)])
        });
    }

    pub(crate) fn combine(
        &self,
        session: &Session,
        area: Rect,
        (width, height): (i32, i32),
        mixed: impl Fn(usize, u32) -> u32,
    ) {
        let mut surface = self.surface.lock();
        for part in self.clip.parts() {
            let part = part.intersection(&area).intersection(&surface.bounds());
            for y in part.top..part.bottom {
                for x in part.left..part.right {
                    let from_x = (x - area.left) * width / area.width();
                    let from_y = (y - area.top) * height / area.height();
                    let below = surface.read(x, y);
                    let above = mixed((from_y * width + from_x) as usize, below);
                    if above != below {
                        surface.write(x, y, above);
                    }
                }
            }
        }
        drop(surface);
        self.touched(session, area);
    }
}

impl Gdi {
    pub(crate) fn create_dc(&self, target: Target, limit: Option<Region>) -> Result<u32, NtStatus> {
        let (dc, address) = self.make_dc(target, limit)?;
        Ok(self.insert(GdiObject::Dc(dc), address))
    }

    pub(crate) fn aim(&self, handle: u32, target: Target) {
        if let Some(dc) = self.dc(handle) {
            dc.lock().target = target;
        }
    }

    pub(crate) fn limit(&self, handle: u32, limit: Option<Region>) {
        if let Some(dc) = self.dc(handle) {
            dc.lock().limit = limit;
        }
    }

    pub(crate) fn create_attended_dc(&self, target: Target) -> Result<u32, NtStatus> {
        let (dc, address) = self.make_dc(target, None)?;
        Ok(self.insert(GdiObject::AttendedDc(dc), address))
    }

    fn make_dc(
        &self,
        target: Target,
        limit: Option<Region>,
    ) -> Result<(Arc<Mutex<Dc>>, u64), NtStatus> {
        let shown = ShownPart::new(PartKind::DeviceContext)?;
        let address = shown.address();
        let color = |offset: usize, value: u32| field(address, offset).write([value, value]);
        field(address, attributes::BRUSH).write(u64::from(self.stock(STOCK_WHITE_BRUSH)))?;
        field(address, attributes::COLOR_SPACE).write(u64::from(self.stock(STOCK_COLOR_SPACE)))?;
        field(address, attributes::PEN).write(u64::from(self.stock(STOCK_BLACK_PEN)))?;
        field(address, attributes::FONT).write(u64::from(self.stock(STOCK_SYSTEM_FONT)))?;
        color(attributes::BACKGROUND, 0xff_ffff)?;
        color(attributes::TEXT_COLOR, 0)?;
        color(attributes::BRUSH_COLOR, 0xff_ffff)?;
        color(attributes::PEN_COLOR, 0)?;
        field(address, attributes::MAP_MODE).write(MAP_TEXT)?;
        field(address, attributes::SCALE).write(1u32)?;
        field(address, attributes::CHANGES).write(attributes::CHARSET_CHANGED)?;
        field(address, attributes::WAYS).write(attributes::WAYS_CHANGED)?;
        field(address, attributes::GRAPHICS_MODE).write(1u32)?;
        field(address, attributes::DRAW_MODE).write([DRAW_COPY_PEN, BACKGROUND_OPAQUE, 1, 1])?;
        field(address, attributes::LOGICAL_MODES).write([u32::from(BACKGROUND_OPAQUE), 1, 1])?;
        field(address, attributes::WINDOW_EXTENT).write(Point { x: 1, y: 1 })?;
        field(address, attributes::VIEWPORT_EXTENT).write(Point { x: 1, y: 1 })?;
        let dc = Dc {
            target,
            attributes: address,
            bitmap: self.stock(STOCK_DEFAULT_BITMAP),
            font: self.stock(STOCK_SYSTEM_FONT),
            clip: None,
            limit,
            settings: Settings {
                world: Transform::IDENTITY,
                path: Trace::None,
                palette: self.stock(STOCK_DEFAULT_PALETTE),
                miter_limit: 10.0,
                turn: Turn::default(),
                adjustment: Adjustment::default(),
                color_space: 0,
            },
            saved: Vec::new(),
            drawn: Drawn {
                is_followed: target == Target::Recording,
                bounds: Rect::default(),
            },
            _shown: shown,
        };
        Ok((Arc::new(Mutex::new(dc)), address))
    }

    pub(crate) fn device_bounds(&self, session: &Session, dc: &Dc) -> Rect {
        match dc.target {
            Target::Memory => match self.get(dc.bitmap) {
                Some(GdiObject::Bitmap(bitmap)) => bitmap.bounds,
                _ => Rect::default(),
            },
            Target::Screen | Target::Recording => session.screen(),
            Target::Page { width, height } => Rect::from_size(0, 0, width, height),
            Target::Window { handle, area } => {
                let windows = session.windows.lock();
                windows.get(handle).map_or(Rect::default(), |window| {
                    let rect = match area {
                        Area::Window => window.rect,
                        _ => window.client,
                    };
                    rect.offset(rect.origin().negated())
                })
            }
        }
    }

    pub(crate) fn canvas(&self, session: &Session, handle: u32) -> Option<Canvas> {
        const REACH: i32 = 1 << 24;
        let whole = self.dc(handle)?;
        let dc = whole.lock();
        let follower = dc.drawn.is_followed.then(|| whole.clone());
        let attributes = dc.drawing().ok()?;
        let mut newly_painted = None;
        let (surface, origin, mut clip, on_screen) = match dc.target {
            Target::Memory | Target::Page { .. } => {
                let (surface, bounds) = self.look(dc.bitmap, |object| match object {
                    GdiObject::Bitmap(bitmap) => Some((bitmap.surface.clone(), bitmap.bounds)),
                    _ => None,
                })?;
                (surface, Point::default(), Region::from(bounds), None)
            }
            Target::Screen => return None,
            Target::Recording => {
                let everywhere = Rect::new(-REACH, -REACH, REACH, REACH);
                let unseen = Surface::new(1, 1, Format::Rgb32, false);
                let surface = Arc::new(Mutex::new(unseen));
                (surface, Point::default(), everywhere.into(), None)
            }
            Target::Window { handle, area } => {
                let windows = session.windows.lock();
                let window = windows.get(handle)?;
                let start = match area {
                    Area::Window => window.rect.origin(),
                    _ => window.client.origin(),
                };
                newly_painted = (!window.is_painted).then_some(handle);
                let mut clip = windows.visible_region(handle, area);
                if let Some(limit) = &dc.limit {
                    clip.intersect_region(limit);
                }
                let top = windows.get(windows.top_level(handle))?;
                let sheet = windows.sheet_of(handle)?;
                let corner = sheet.rect.origin();
                let on_screen = OnScreen {
                    top: top.handle,
                    apart_at: (sheet.handle != top.handle).then(|| Point {
                        x: corner.x - top.rect.left,
                        y: corner.y - top.rect.top,
                    }),
                };
                let sheet = sheet.handle;
                drop(windows);
                clip.offset(corner.negated());
                let origin = Point {
                    x: start.x - corner.x,
                    y: start.y - corner.y,
                };
                let surface = session.display.surface(sheet)?;
                (surface, origin, clip, Some(on_screen))
            }
        };
        if let Some(own) = &dc.clip {
            let mut own = own.clone();
            own.offset(origin);
            clip.intersect_region(&own);
        }
        Some(Canvas {
            surface,
            origin,
            clip,
            attributes,
            miter_limit: dc.settings.miter_limit,
            on_screen,
            newly_painted,
            follower,
        })
    }

    fn brush_of(&self, handle: u32) -> Option<Brush> {
        match self.get(handle)? {
            GdiObject::Brush(brush) => Some(brush),
            _ => None,
        }
    }

    pub(crate) fn paint_of(&self, canvas: &Canvas, brush: u32) -> Paint {
        self.brush_of(brush)
            .map_or(Paint::None, |brush| self.paint_with(canvas, &brush))
    }

    pub(crate) fn paint_with(&self, canvas: &Canvas, brush: &Brush) -> Paint {
        let attributes = &canvas.attributes;
        let own = field(attributes.address, attributes::BRUSH_COLOR + 4)
            .read()
            .unwrap_or_default();
        let brush_origin: Point = field(attributes.address, attributes::BRUSH_ORIGIN)
            .read()
            .unwrap_or_default();
        let origin = Point {
            x: canvas.origin.x + brush_origin.x,
            y: canvas.origin.y + brush_origin.y,
        };
        let background = attributes.is_opaque.then_some(attributes.background);
        brush.paint(attributes.text, background, own, origin)
    }

    pub(crate) fn selected_brush(&self, canvas: &Canvas) -> Paint {
        let handle: u64 = field(canvas.attributes.address, attributes::BRUSH)
            .read()
            .unwrap_or_default();
        self.paint_of(canvas, handle as u32)
    }

    pub(crate) fn selected_pen(&self, canvas: &Canvas) -> Option<(Pen, u32)> {
        const NULL: u32 = 5;
        let address = canvas.attributes.address;
        let handle: u64 = field(address, attributes::PEN).read().ok()?;
        let GdiObject::Pen(pen) = self.get(handle as u32)? else {
            return None;
        };
        if pen.kind() == NULL {
            return None;
        }
        let color = match pen.color {
            Some(color) => color,
            None => field(address, attributes::PEN_COLOR + 4).read().ok()?,
        };
        Some((pen, from_color_ref(color)))
    }

    pub(crate) fn selected_font(&self, dc: u32) -> Option<Arc<Font>> {
        let dc = self.dc(dc)?;
        let drawing = dc.lock().drawing().ok()?;
        self.font_for(&drawing)
    }

    pub(crate) fn font_for(&self, drawing: &Attributes) -> Option<Arc<Font>> {
        let handle: u64 = field(drawing.address, attributes::FONT).read().ok()?;
        let font = self.look(handle as u32, |object| match object {
            GdiObject::Font(font) => Some(*font),
            _ => None,
        })?;
        let wanted = Wanted::new(font, drawing.text_scale(), &drawing.world());
        Some(fonts().realize(wanted))
    }

    pub(crate) fn attributes(&self, dc: u32) -> Option<Attributes> {
        self.dc(dc)?.lock().drawing().ok()
    }

    pub(crate) fn note_bitmap(&self, dc: &Dc) {
        let bitmap = self.get(dc.bitmap);
        let has_section = matches!(bitmap, Some(GdiObject::Bitmap(bitmap)) if bitmap.is_section);
        let at = field::<u32>(dc.attributes, attributes::FLAGS);
        let flags = at.read().unwrap_or_default() & !attributes::HAS_SECTION;
        let section = if has_section {
            attributes::HAS_SECTION
        } else {
            0
        };
        let _ = at.write(flags | section);
    }

    pub(crate) fn save(&self, handle: u32) -> i32 {
        let Some(dc) = self.dc(handle) else {
            return 0;
        };
        let mut dc = dc.lock();
        let mut bytes = vec![0; attributes::LEN];
        if rikka_nt_kernel::subsystem::copy_in(dc.attributes, &mut bytes).is_err() {
            return 0;
        }
        let saved = Saved {
            attributes: bytes,
            clip: dc.clip.clone(),
            bitmap: dc.bitmap,
            settings: dc.settings.clone(),
        };
        dc.saved.push(saved);
        dc.saved.len() as i32
    }

    pub(crate) fn restore(&self, handle: u32, level: i32) -> bool {
        let Some(dc) = self.dc(handle) else {
            return false;
        };
        let mut dc = dc.lock();
        let depth = dc.saved.len() as i32;
        let wanted = if level < 0 { depth + level + 1 } else { level };
        if !(1..=depth).contains(&wanted) {
            return false;
        }
        dc.saved.truncate(wanted as usize);
        let Some(saved) = dc.saved.pop() else {
            return false;
        };
        dc.clip = saved.clip;
        dc.bitmap = saved.bitmap;
        dc.settings = saved.settings;
        let is_restored =
            rikka_nt_kernel::subsystem::copy_out(dc.attributes, &saved.attributes).is_ok();
        self.note_bitmap(&dc);
        let font: User<u64> = field(dc.attributes, attributes::FONT);
        dc.font = font.read().unwrap_or_default() as u32;
        is_restored
    }
}
