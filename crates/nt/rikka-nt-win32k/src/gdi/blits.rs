use std::sync::Arc;

use rikka_nt_abi::Plain;
use rikka_nt_kernel::subsystem::User;
use rikka_nt_shared::Mutex;
use rikka_types::Point as Spot;
use rikka_vector::Transform;

use super::dc::Canvas;
use super::dib::{Description, Header};
use super::draw::draw;
use super::figures::fill_turned;
use super::passing::{self, Grid};
use super::rows;
use super::shapes::spot;
use super::surface::{Paint, RasterOperation, Surface, Writes};
use super::table::{Gdi, GdiObject};
use crate::geometry::{Point, Rect, Region};
use crate::oem;
use crate::session::Session;

pub(super) struct Picture {
    pub(super) area: Rect,
    pub(super) pixels: Vec<u32>,
}

impl Picture {
    fn read(surface: &Surface, area: Rect) -> Self {
        let mut pixels = Vec::with_capacity((area.width() * area.height()).max(0) as usize);
        for y in area.top..area.bottom {
            match surface.row32(y) {
                Some(row) if area.left >= 0 && area.right <= surface.width => {
                    pixels.extend_from_slice(&row[area.left as usize..area.right as usize]);
                }
                _ => pixels.extend((area.left..area.right).map(|x| surface.read(x, y))),
            }
        }
        Self { area, pixels }
    }

    fn at(&self, x: i32, y: i32) -> u32 {
        let index = (y - self.area.top) * self.area.width() + (x - self.area.left);
        self.pixels.get(index as usize).copied().unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
pub(super) struct Mapping {
    pub(super) target: Rect,
    source: Rect,
    mirrors_x: bool,
    mirrors_y: bool,
    turned: Option<Transform>,
}

impl Mapping {
    fn new(target: Rect, source: Rect) -> Self {
        let mirrors = |target: i32, source: i32| (target < 0) != (source < 0);
        Self {
            mirrors_x: mirrors(target.width(), source.width()),
            mirrors_y: mirrors(target.height(), source.height()),
            target: target.normalized(),
            source: source.normalized(),
            turned: None,
        }
    }

    fn turned(corners: [Spot; 3], source: Rect) -> Option<Self> {
        let [first, right, below] = corners;
        let (width, height) = (source.width() as f32, source.height() as f32);
        let across = |from: f32, to: f32, len: f32| (to - from) / len;
        let way =
            Transform::translate(-source.left as f32, -source.top as f32).then(Transform::new(
                across(first.x, right.x, width),
                across(first.y, right.y, width),
                across(first.x, below.x, height),
                across(first.y, below.y, height),
                first.x,
                first.y,
            ));
        let last = Spot::new(right.x + below.x - first.x, right.y + below.y - first.y);
        let all = [first, right, below, last];
        let least = |of: fn(&Spot) -> f32| all.iter().map(of).fold(f32::INFINITY, f32::min);
        let most = |of: fn(&Spot) -> f32| all.iter().map(of).fold(f32::NEG_INFINITY, f32::max);
        Some(Self {
            target: Rect::new(
                least(|spot| spot.x).floor() as i32,
                least(|spot| spot.y).floor() as i32,
                most(|spot| spot.x).ceil() as i32,
                most(|spot| spot.y).ceil() as i32,
            ),
            source: source.normalized(),
            mirrors_x: false,
            mirrors_y: false,
            turned: Some(way.inverse()?),
        })
    }

    fn placed(canvas: &Canvas, target: Rect, source: Rect) -> Option<Self> {
        if !canvas.attributes.is_turned() {
            return Some(Self::new(place_signed(canvas, target), source));
        }
        let device = canvas.attributes.device();
        let corners = [
            (target.left, target.top),
            (target.right, target.top),
            (target.left, target.bottom),
        ];
        let corners = corners.map(|(x, y)| {
            let at = device.apply(spot(Point { x, y }));
            Spot::new(at.x + canvas.origin.x as f32, at.y + canvas.origin.y as f32)
        });
        Self::turned(corners, source)
    }

    fn is_plain(&self) -> bool {
        let size = |rect: &Rect| (rect.width(), rect.height());
        self.turned.is_none()
            && !self.mirrors_x
            && !self.mirrors_y
            && size(&self.target) == size(&self.source)
    }

    pub(super) fn way_to_source(&self) -> Option<Point> {
        self.is_plain().then(|| Point {
            x: self.source.left - self.target.left,
            y: self.source.top - self.target.top,
        })
    }

    fn seen_source(&self, clip: &Region) -> Rect {
        if !self.is_plain() {
            return self.source;
        }
        let seen = self.target.intersection(&clip.bounds());
        seen.offset(Point {
            x: self.source.left - self.target.left,
            y: self.source.top - self.target.top,
        })
    }

    fn target_within(&self, bounds: Rect) -> Rect {
        if self.turned.is_some() {
            return self.target;
        }
        let (target, source) = (self.target, self.source);
        let seen = source.intersection(&bounds);
        let (left, right) = reached(
            (seen.left - source.left, seen.right - source.left),
            (target.left, target.width()),
            source.width(),
            self.mirrors_x,
        );
        let (top, bottom) = reached(
            (seen.top - source.top, seen.bottom - source.top),
            (target.top, target.height()),
            source.height(),
            self.mirrors_y,
        );
        Rect::new(left, top, right, bottom)
    }

    fn source_of(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        const MIDDLE: f32 = 0.5;
        if let Some(way) = &self.turned {
            let at = way.apply(Spot::new(x as f32 + MIDDLE, y as f32 + MIDDLE));
            let at = Point {
                x: at.x.floor() as i32,
                y: at.y.floor() as i32,
            };
            return self.source.contains(at).then_some((at.x, at.y));
        }
        Some((self.column_of(x), self.line_of(y)))
    }

    pub(super) fn column_of(&self, x: i32) -> i32 {
        let source = (self.source.left, self.source.width());
        let target = (self.target.left, self.target.width());
        along(x, target, source, self.mirrors_x)
    }

    pub(super) fn line_of(&self, y: i32) -> i32 {
        let source = (self.source.top, self.source.height());
        let target = (self.target.top, self.target.height());
        along(y, target, source, self.mirrors_y)
    }
}

fn along(at: i32, target: (i32, i32), source: (i32, i32), mirrors: bool) -> i32 {
    let ((start, len), (source, source_len)) = (target, source);
    let mut offset = if len == source_len {
        at - start
    } else {
        (i64::from(at - start) * i64::from(source_len) / i64::from(len.max(1))) as i32
    };
    if mirrors {
        offset = source_len - 1 - offset;
    }
    source + offset
}

fn reached(
    (first, end): (i32, i32),
    (start, len): (i32, i32),
    source_len: i32,
    mirrors: bool,
) -> (i32, i32) {
    let (first, end) = if mirrors {
        (source_len - end, source_len - first)
    } else {
        (first, end)
    };
    let edge = |offset: i32| {
        let source_len = i64::from(source_len.max(1));
        let scaled = i64::from(offset) * i64::from(len);
        start + (scaled + source_len - 1).div_euclid(source_len) as i32
    };
    (edge(first), edge(end))
}

fn copy_picture(
    session: &Session,
    gdi: &Gdi,
    canvas: &Canvas,
    mapping: Mapping,
    picture: &Picture,
    code: u32,
) {
    if mapping.turned.is_none() {
        let mut surface = canvas.surface.lock();
        let source = Grid::of_picture(picture);
        show_upright(gdi, canvas, &mut surface, &mapping, source, code);
        drop(surface);
        canvas.replaced(session, mapping.target, RasterOperation::from_code(code));
    } else {
        let operation = RasterOperation::from_code(code);
        let paint = gdi.selected_brush(canvas);
        canvas
            .surface
            .lock()
            .copy(&mapping.target, &canvas.clip, &paint, operation, |x, y| {
                let (x, y) = mapping.source_of(x, y)?;
                Some(picture.at(x, y))
            });
        canvas.touched(session, mapping.target);
    }
}

fn show_upright(
    gdi: &Gdi,
    canvas: &Canvas,
    surface: &mut Surface,
    mapping: &Mapping,
    source: Grid<'_>,
    code: u32,
) {
    let operation = RasterOperation::from_code(code);
    let paint = if operation.uses_pattern() {
        gdi.selected_brush(canvas)
    } else {
        Paint::None
    };
    passing::show(surface, &canvas.clip, mapping, source, &paint, operation);
}

fn copy_given(
    session: &Session,
    gdi: &Gdi,
    canvas: &Canvas,
    mapping: Mapping,
    given: &Surface,
    code: u32,
) {
    if mapping.turned.is_none()
        && let Some(source) = Grid::of_surface(given)
    {
        let mut surface = canvas.surface.lock();
        if !surface.overlaps(given) {
            show_upright(gdi, canvas, &mut surface, &mapping, source, code);
            drop(surface);
            canvas.replaced(session, mapping.target, RasterOperation::from_code(code));
            return;
        }
    }
    let picture = Picture::read(given, mapping.seen_source(&canvas.clip));
    copy_picture(session, gdi, canvas, mapping, &picture, code);
}

fn signed_rect(x: i32, y: i32, width: i32, height: i32) -> Rect {
    Rect {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    }
}

fn place_signed(canvas: &Canvas, rect: Rect) -> Rect {
    let first = canvas.place_point(rect.origin());
    let last = canvas.place_point(Point {
        x: rect.right,
        y: rect.bottom,
    });
    Rect {
        left: first.x,
        top: first.y,
        right: last.x,
        bottom: last.y,
    }
}

fn stretch(
    dc: u32,
    target: Rect,
    source_dc: u32,
    source: Rect,
    code: u32,
    background: Option<u32>,
) -> bool {
    draw(dc, |session, gdi, mut canvas| {
        if !RasterOperation::from_code(code).uses_source() {
            let paint = gdi.selected_brush(&canvas);
            let operation = RasterOperation::from_code(code);
            if canvas.attributes.is_turned() {
                fill_turned(session, &canvas, target, &paint, operation);
            } else {
                let target = place_signed(&canvas, target).normalized();
                canvas.fill(session, target, &paint, operation);
            }
            return true;
        }
        let Some(from) = gdi.canvas(session, source_dc) else {
            return true;
        };
        let Some(mapping) = Mapping::placed(&canvas, target, place_signed(&from, source)) else {
            return true;
        };
        let there = from.surface.lock().bounds();
        canvas.clip.clip(&mapping.target_within(there));
        let adjustment = gdi
            .dc(dc)
            .map(|dc| dc.lock().settings.adjustment)
            .filter(|given| !given.is_usual() && canvas.attributes.smooths_pictures());
        if mapping.turned.is_none()
            && adjustment.is_none()
            && let Some((mut surface, source)) = passing::both(&canvas, &from)
            && surface.format.bits() != 1
            && let Some(grid) = Grid::of_surface(&source)
        {
            show_upright(gdi, &canvas, &mut surface, &mapping, grid, code);
            drop((surface, source));
            canvas.replaced(session, mapping.target, RasterOperation::from_code(code));
            return true;
        }
        let mut picture = {
            let surface = from.surface.lock();
            let seen = mapping.seen_source(&canvas.clip);
            let mut picture = Picture::read(&surface, seen);
            let target_bits = canvas_bits(&canvas, &from);
            if surface.format.bits() == 1 && target_bits != 1 {
                let (text, own) = (canvas.attributes.text, canvas.attributes.background);
                let background = background.unwrap_or(own);
                for pixel in &mut picture.pixels {
                    *pixel = if *pixel & 0xff_ffff == 0 {
                        text
                    } else {
                        background
                    };
                }
            }
            picture
        };
        if canvas_bits(&canvas, &from) == 1 && !Arc::ptr_eq(&canvas.surface, &from.surface) {
            let key = from.attributes.background & 0xff_ffff;
            if from.surface.lock().format.bits() != 1 {
                for pixel in &mut picture.pixels {
                    *pixel = if *pixel & 0xff_ffff == key {
                        0xffff_ffff
                    } else {
                        0xff00_0000
                    };
                }
            }
        }
        if let Some(adjustment) = adjustment {
            for pixel in &mut picture.pixels {
                let [blue, green, red, alpha] = pixel.to_le_bytes();
                let [red, green, blue] = adjustment.apply([red, green, blue]);
                *pixel = u32::from_le_bytes([blue, green, red, alpha]);
            }
        }
        copy_picture(session, gdi, &canvas, mapping, &picture, code);
        true
    })
}

fn canvas_bits(canvas: &Canvas, locked: &Canvas) -> u32 {
    if Arc::ptr_eq(&canvas.surface, &locked.surface) {
        return 32;
    }
    canvas.surface.lock().format.bits()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn bit_blt(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    code: u32,
    background: u32,
    _flags: u32,
) -> bool {
    let background = (background != u32::MAX).then(|| super::surface::from_color_ref(background));
    stretch(
        dc,
        signed_rect(x, y, width, height),
        source_dc,
        signed_rect(source_x, source_y, width, height),
        code,
        background,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stretch_blt(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    source_width: i32,
    source_height: i32,
    code: u32,
    _background: u32,
) -> bool {
    stretch(
        dc,
        signed_rect(x, y, width, height),
        source_dc,
        signed_rect(source_x, source_y, source_width, source_height),
        code,
        None,
    )
}

struct MaskBits {
    surface: Arc<Mutex<Surface>>,
    corner: Point,
}

impl MaskBits {
    fn new(gdi: &Gdi, bitmap: u32, corner: Point) -> Option<Self> {
        match gdi.get(bitmap)? {
            GdiObject::Bitmap(bitmap) => Some(Self {
                surface: bitmap.surface,
                corner,
            }),
            _ => None,
        }
    }

    fn is_set(&self, x: i32, y: i32) -> bool {
        let surface = self.surface.lock();
        let at = Point {
            x: x + self.corner.x,
            y: y + self.corner.y,
        };
        surface.bounds().contains(at) && surface.read(at.x, at.y) & 0xff_ffff != 0
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn mask_blt(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    mask: u32,
    mask_x: i32,
    mask_y: i32,
    code: u32,
    background: u32,
) -> bool {
    if mask == 0 {
        return bit_blt(
            dc, x, y, width, height, source_dc, source_x, source_y, code, background, 0,
        );
    }
    draw(dc, |session, gdi, canvas| {
        let corner = Point {
            x: mask_x,
            y: mask_y,
        };
        let Some(mask) = MaskBits::new(gdi, mask, corner) else {
            return false;
        };
        let set = RasterOperation::from_code(code);
        let unset = RasterOperation((code >> 24) as u8);
        let source = signed_rect(source_x, source_y, width, height);
        let Some(from) = gdi.canvas(session, source_dc) else {
            return true;
        };
        let source = place_signed(&from, source);
        let Some(mapping) = Mapping::placed(&canvas, signed_rect(x, y, width, height), source)
        else {
            return true;
        };
        let picture = Picture::read(&from.surface.lock(), mapping.source);
        let reached = mapping.target_within(from.surface.lock().bounds());
        let paint = gdi.selected_brush(&canvas);
        let mut surface = canvas.surface.lock();
        for part in canvas.clip.parts() {
            let part = part.intersection(&reached).intersection(&surface.bounds());
            for (x, y) in
                (part.top..part.bottom).flat_map(|y| (part.left..part.right).map(move |x| (x, y)))
            {
                let Some((from_x, from_y)) = mapping.source_of(x, y) else {
                    continue;
                };
                let inside = (from_x - mapping.source.left, from_y - mapping.source.top);
                let operation = if mask.is_set(inside.0, inside.1) {
                    set
                } else {
                    unset
                };
                let pattern = paint.at(x, y).unwrap_or_default();
                let below = surface.read(x, y);
                let pixel = operation.apply(pattern, picture.at(from_x, from_y), below);
                surface.write(x, y, pixel);
            }
        }
        drop(surface);
        canvas.touched(session, mapping.target);
        true
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn turned_blt(
    dc: u32,
    corners: User<[Point; 3]>,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    width: i32,
    height: i32,
    mask: u32,
    mask_x: i32,
    mask_y: i32,
    _background: u32,
) -> bool {
    let Ok(corners) = corners.cast::<Point>().read_all(3) else {
        return false;
    };
    draw(dc, |session, gdi, canvas| {
        let corner = Point {
            x: mask_x,
            y: mask_y,
        };
        let mask = MaskBits::new(gdi, mask, corner);
        let Some(from) = gdi.canvas(session, source_dc) else {
            return true;
        };
        let source = place_signed(&from, signed_rect(source_x, source_y, width, height));
        let corners = [corners[0], corners[1], corners[2]].map(|at| spot(canvas.place_point(at)));
        let Some(mapping) = Mapping::turned(corners, source) else {
            return true;
        };
        let picture = Picture::read(&from.surface.lock(), mapping.source);
        canvas.surface.lock().copy(
            &mapping.target,
            &canvas.clip,
            &Paint::None,
            RasterOperation::SOURCE_COPY,
            |x, y| {
                let (x, y) = mapping.source_of(x, y)?;
                let inside = (x - mapping.source.left, y - mapping.source.top);
                let is_shown = mask
                    .as_ref()
                    .is_none_or(|mask| mask.is_set(inside.0, inside.1));
                is_shown.then(|| picture.at(x, y))
            },
        );
        canvas.touched(session, mapping.target);
        true
    })
}

pub(crate) fn sign_blt(dc: u32, x: i32, y: i32, number: u32, code: u32) -> bool {
    draw(dc, |session, gdi, canvas| {
        let Some(picture) = oem::picture(number as u16) else {
            return false;
        };
        let size = Rect::from_size(0, 0, picture.width, picture.height);
        let target = Rect::from_size(x, y, picture.width, picture.height);
        let Some(mapping) = Mapping::placed(&canvas, target, size) else {
            return true;
        };
        let picture = Picture {
            area: size,
            pixels: picture.pixels,
        };
        copy_picture(session, gdi, &canvas, mapping, &picture, code);
        true
    })
}

#[allow(clippy::too_many_arguments)]
fn composite(
    dc: u32,
    target: Rect,
    source_dc: u32,
    source: Rect,
    mix: impl Fn(&[u32], &mut [u32]),
) -> bool {
    draw(dc, |session, gdi, canvas| {
        let Some(from) = gdi.canvas(session, source_dc) else {
            return true;
        };
        let source = place_signed(&from, source).normalized();
        let Some(mapping) = Mapping::placed(&canvas, target, source) else {
            return true;
        };
        let clip = &canvas.clip;
        if mapping.turned.is_none()
            && let Some((mut surface, source)) = passing::both(&canvas, &from)
            && let Some(grid) = Grid::of_surface(&source)
        {
            passing::pass(&mut surface, clip, &mapping, grid, |_, source, below| {
                mix(source, below);
            });
            drop((surface, source));
            canvas.touched(session, mapping.target);
            return true;
        }
        let picture = Picture::read(&from.surface.lock(), mapping.seen_source(clip));
        let mut surface = canvas.surface.lock();
        if mapping.turned.is_none() {
            let grid = Grid::of_picture(&picture);
            passing::pass(&mut surface, clip, &mapping, grid, |_, source, below| {
                mix(source, below);
            });
        } else {
            surface.change_rows(&mapping.target, clip, Writes::All, |at, below| {
                for (x, below) in (at.x..).zip(below) {
                    if let Some((x, y)) = mapping.source_of(x, at.y) {
                        mix(&[picture.at(x, y)], std::slice::from_mut(below));
                    }
                }
            });
        }
        drop(surface);
        canvas.touched(session, mapping.target);
        true
    })
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn alpha_blend(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    source_width: i32,
    source_height: i32,
    function: u32,
    _transform: u64,
) -> bool {
    let [_, _, constant, format] = function.to_le_bytes();
    let has_alpha = format & 1 != 0;
    composite(
        dc,
        signed_rect(x, y, width, height),
        source_dc,
        signed_rect(source_x, source_y, source_width, source_height),
        |source, below| rows::blend(constant, has_alpha, source, below),
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn transparent_blt(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_dc: u32,
    source_x: i32,
    source_y: i32,
    source_width: i32,
    source_height: i32,
    color: u32,
) -> bool {
    let key = super::surface::from_color_ref(color) & 0xff_ffff;
    composite(
        dc,
        signed_rect(x, y, width, height),
        source_dc,
        signed_rect(source_x, source_y, source_width, source_height),
        |source, below| {
            for (below, source) in below.iter_mut().zip(source) {
                if source & 0xff_ffff != key {
                    *below = *source;
                }
            }
        },
    )
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub(crate) struct Vertex {
    x: i32,
    y: i32,
    color: [u16; 4],
}

unsafe impl Plain for Vertex {}

pub(crate) fn gradient_fill(
    dc: u32,
    vertices: User<Vertex>,
    _vertex_count: u32,
    mesh: User<[u32; 2]>,
    count: u32,
    mode: u32,
) -> bool {
    const HORIZONTAL: u32 = 0;
    const VERTICAL: u32 = 1;
    if !matches!(mode, HORIZONTAL | VERTICAL) {
        tracing::debug!(mode, "unknown gradient");
        return false;
    }
    draw(dc, |session, _, canvas| {
        for index in 0..count as usize {
            let Ok([first, last]) = mesh.at(index).read() else {
                return false;
            };
            let vertex = |index: u32| vertices.at(index as usize).read();
            let (Ok(first), Ok(last)) = (vertex(first), vertex(last)) else {
                return false;
            };
            let area = canvas.place(Rect::new(first.x, first.y, last.x, last.y).normalized());
            let len = if mode == VERTICAL {
                area.height()
            } else {
                area.width()
            };
            for step in 0..len {
                let channel = |index: usize| {
                    let (from, to) = (i64::from(first.color[index]), i64::from(last.color[index]));
                    ((from + (to - from) * i64::from(step) / i64::from(len)) >> 8) as u32
                };
                let color = channel(3) << 24 | channel(0) << 16 | channel(1) << 8 | channel(2);
                let run = if mode == VERTICAL {
                    Rect::new(area.left, area.top + step, area.right, area.top + step + 1)
                } else {
                    Rect::new(
                        area.left + step,
                        area.top,
                        area.left + step + 1,
                        area.bottom,
                    )
                };
                let paint = Paint::Solid(color);
                canvas.fill(session, run, &paint, RasterOperation::PATTERN_COPY);
            }
        }
        true
    })
}

fn read_description(gdi: &Gdi, dc: u32, info: User<Header>, usage: u32) -> Option<Description> {
    let palette = gdi.palette_of(dc);
    Description::read(info, usage, &palette).ok()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn stretch_dib(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_x: i32,
    source_y: i32,
    source_width: i32,
    source_height: i32,
    bits: User<u8>,
    info: User<Header>,
    usage: u32,
    code: u32,
    _info_len: u32,
    _bits_len: u32,
    _transform: u64,
) -> i32 {
    let mut lines = 0;
    draw(dc, |session, gdi, canvas| {
        let Some(description) = read_description(gdi, dc, info, usage) else {
            return false;
        };
        lines = description.height;
        if bits.is_null() || bits.cast::<u8>().read().is_err() {
            return bits.is_null();
        }
        let Ok(picture) = description.picture_at(bits.address()) else {
            return false;
        };
        let source_y = if description.is_bottom_up {
            description.height - source_y - source_height
        } else {
            source_y
        };
        let source = signed_rect(source_x, source_y, source_width, source_height);
        let target = signed_rect(x, y, width, height);
        let Some(mapping) = Mapping::placed(&canvas, target, source) else {
            return true;
        };
        copy_given(session, gdi, &canvas, mapping, &picture, code);
        true
    });
    lines
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn set_dib_to_device(
    dc: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    source_x: i32,
    source_y: i32,
    first_line: u32,
    line_count: u32,
    bits: User<u8>,
    info: User<Header>,
    usage: u32,
    _bits_len: u32,
    _info_len: u32,
    _transforms: u32,
    _transform: u64,
) -> i32 {
    let mut lines = 0;
    draw(dc, |session, gdi, canvas| {
        let Some(mut description) = read_description(gdi, dc, info, usage) else {
            return false;
        };
        if bits.cast::<u8>().read().is_err() {
            return false;
        }
        let whole = description.height;
        if first_line >= whole as u32 {
            return false;
        }
        let first_line = first_line as i32;
        lines = (line_count.min(i32::MAX as u32) as i32).min(if description.is_bottom_up {
            whole - first_line
        } else {
            i32::MAX - first_line
        });
        description.height = lines.min(whole);
        let Ok(given) = description.picture_at(bits.address()) else {
            return false;
        };
        let source_top = (first_line + lines).saturating_sub(source_y.saturating_add(height));
        let target = canvas.place(Rect::from_size(x, y, width, height));
        let source = Rect::from_size(source_x, source_top, width, height);
        let present = source.intersection(&given.bounds());
        let moved = Rect::from_size(
            target.left + present.left - source.left,
            target.top + present.top - source.top,
            present.width(),
            present.height(),
        );
        const SOURCE_COPY: u32 = 0x00cc_0020;
        let mapping = Mapping::new(moved, present);
        copy_given(session, gdi, &canvas, mapping, &given, SOURCE_COPY);
        true
    });
    lines
}
