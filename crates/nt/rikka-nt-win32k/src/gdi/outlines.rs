use std::borrow::Cow;

use rikka_nt_kernel::subsystem::{User, copy_out};
use rikka_nt_measures::font::{GlyphFormat, glyph_picture};
use rikka_types::Point;
use rikka_vector::{Path, Segment, Transform};

use super::font::{Font, Mask, fill};
use super::gdi;

const FAILED: u32 = u32::MAX;
const FIXED_ONE: f32 = 65536.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wanted {
    Measures,
    Bitmap,
    Levels(u32),
    Curves,
    Cubics,
}

impl Wanted {
    fn from_format(format: u32) -> Option<Self> {
        Some(match format {
            0 => Self::Measures,
            1 => Self::Bitmap,
            2 => Self::Curves,
            3 => Self::Cubics,
            4 => Self::Levels(4),
            5 => Self::Levels(16),
            6 => Self::Levels(64),
            _ => return None,
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn glyph_outline(
    dc: u32,
    letter: u32,
    format: u32,
    metrics: User<[i32; 5]>,
    len: u32,
    to: User<u8>,
    matrix: User<[i32; 4]>,
    _ignores_rotation: bool,
) -> u32 {
    const GLYPH_INDEX: u32 = 0x0080;
    const NOT_HINTED: u32 = 0x0100;
    let Some(wanted) = Wanted::from_format(format & !(GLYPH_INDEX | NOT_HINTED)) else {
        tracing::debug!(format, "unknown glyph format");
        return FAILED;
    };
    let Some(font) = gdi().and_then(|gdi| gdi.selected_font(dc)) else {
        return FAILED;
    };
    let glyph = if format & GLYPH_INDEX != 0 {
        font.glyph_by_id(letter as u16)
    } else {
        font.glyph(char::from_u32(letter).unwrap_or(char::REPLACEMENT_CHARACTER))
    };
    let Ok(way) = way_of(matrix) else {
        return FAILED;
    };
    let advance = font.advance(glyph);
    let shape = Shape::new(&font, glyph, way);
    let (along, up) = way.map_or((advance, 0), |way| {
        let end = way.apply(Point::new(advance as f32, 0.0));
        (end.x.round() as i32, -end.y.round() as i32)
    });
    let [left, top, width, height] = shape.bounds();
    let described = [
        width.max(1),
        height.max(1),
        left,
        top,
        along & 0xffff | up << 16,
    ];
    if metrics.write(described).is_err() {
        return FAILED;
    }
    let bytes = match wanted {
        Wanted::Measures => return 0,
        Wanted::Bitmap => picture(&shape.mask, GlyphFormat::Bitmap),
        Wanted::Levels(most) => picture(&shape.mask, GlyphFormat::Levels(most)),
        Wanted::Curves => curves(&shape.path(&font, glyph), false),
        Wanted::Cubics => curves(&shape.path(&font, glyph), true),
    };
    if to.is_null() || len == 0 {
        return bytes.len() as u32;
    }
    if bytes.len() > len as usize {
        return FAILED;
    }
    match copy_out(to.address(), &bytes) {
        Ok(()) => bytes.len() as u32,
        Err(_) => FAILED,
    }
}

fn way_of(matrix: User<[i32; 4]>) -> Result<Option<Transform>, rikka_nt_abi::NtStatus> {
    if matrix.is_null() {
        return Ok(None);
    }
    let [xx, xy, yx, yy] = matrix.read()?.map(|part| part as f32 / FIXED_ONE);
    let is_plain = [xx, xy, yx, yy] == [1.0, 0.0, 0.0, 1.0];
    Ok((!is_plain).then(|| Transform::new(xx, -xy, -yx, yy, 0.0, 0.0)))
}

struct Shape<'f> {
    way: Option<Transform>,
    mask: Cow<'f, Mask>,
}

impl<'f> Shape<'f> {
    fn new(font: &'f Font, glyph: super::font::Glyph, way: Option<Transform>) -> Self {
        let mask = match way {
            None => Cow::Borrowed(font.mask(glyph)),
            Some(way) => Cow::Owned(fill(&font.outline(glyph).transformed(&way))),
        };
        Self { way, mask }
    }

    fn bounds(&self) -> [i32; 4] {
        let Mask {
            left,
            top,
            width,
            height,
            ..
        } = *self.mask;
        [left, top, width, height]
    }

    fn path(&self, font: &Font, glyph: super::font::Glyph) -> Path {
        let path = font.outline(glyph);
        match self.way {
            None => path,
            Some(way) => path.transformed(&way),
        }
    }
}

fn picture(mask: &Mask, format: GlyphFormat) -> Vec<u8> {
    let (width, height) = (mask.width.max(0), mask.height.max(0));
    glyph_picture(&mask.coverage, width as usize, height as usize, format)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u16)]
enum Curve {
    Line = 1,
    Quadratic = 2,
    Cubic = 3,
}

#[derive(Debug, Default)]
struct Contours {
    bytes: Vec<u8>,
    contour_at: usize,
    curve: Option<(Curve, usize)>,
}

impl Contours {
    fn half_at(&mut self, at: usize, value: u16) {
        self.bytes[at..at + 2].copy_from_slice(&value.to_le_bytes());
    }

    fn point(&mut self, point: Point) {
        for part in [point.x, -point.y] {
            let fixed = (part * FIXED_ONE).round() as i32;
            self.bytes.extend_from_slice(&fixed.to_le_bytes());
        }
    }

    fn begin(&mut self, start: Point) {
        const POLYGON: u32 = 24;
        self.end();
        self.contour_at = self.bytes.len();
        self.bytes.extend_from_slice(&0_u32.to_le_bytes());
        self.bytes.extend_from_slice(&POLYGON.to_le_bytes());
        self.point(start);
    }

    fn end(&mut self) {
        self.curve = None;
        let len = (self.bytes.len() - self.contour_at) as u32;
        if len > 0 {
            let at = self.contour_at;
            self.bytes[at..at + 4].copy_from_slice(&len.to_le_bytes());
        }
    }

    fn add(&mut self, kind: Curve, points: &[Point]) {
        const POINT_LEN: usize = 8;
        const HEADER_LEN: usize = 4;
        let at = match self.curve {
            Some((current, at)) if current == kind && kind != Curve::Quadratic => at,
            _ => {
                let at = self.bytes.len();
                self.bytes.extend_from_slice(&(kind as u16).to_le_bytes());
                self.bytes.extend_from_slice(&0_u16.to_le_bytes());
                self.curve = Some((kind, at));
                at
            }
        };
        for point in points {
            self.point(*point);
        }
        let count = (self.bytes.len() - at - HEADER_LEN) / POINT_LEN;
        self.half_at(at + 2, count as u16);
    }
}

fn curves(path: &Path, only_cubics: bool) -> Vec<u8> {
    let between = |from: Point, to: Point| {
        const PART: f32 = 2.0 / 3.0;
        Point::new(
            from.x + (to.x - from.x) * PART,
            from.y + (to.y - from.y) * PART,
        )
    };
    let mut contours = Contours::default();
    for segment in path.segments() {
        match segment {
            Segment::Begin(start) => contours.begin(start),
            Segment::Line(_, end) => contours.add(Curve::Line, &[end]),
            Segment::Quad(start, control, end) if only_cubics => {
                let controls = [between(start, control), between(end, control)];
                contours.add(Curve::Cubic, &[controls[0], controls[1], end]);
            }
            Segment::Quad(_, control, end) => contours.add(Curve::Quadratic, &[control, end]),
            Segment::Cubic(_, first, second, end) => {
                contours.add(Curve::Cubic, &[first, second, end]);
            }
            Segment::End => contours.end(),
        }
    }
    contours.end();
    contours.bytes
}
