use std::fmt;
use std::path::Path;

use rikka_text_font::{OutlineScratch, OutlineSink, Tag};

use crate::Fill;
use crate::coverage;
use crate::error::{Error, Result};
use crate::listing::Icon;

fn axes(fill: Fill) -> [(Tag, f32); 4] {
    let filled = match fill {
        Fill::Filled => 1.0,
        Fill::Outlined => 0.0,
    };
    [
        (Tag::new(b"FILL"), filled),
        (Tag::new(b"wght"), 400.0),
        (Tag::new(b"GRAD"), 0.0),
        (Tag::new(b"opsz"), 24.0),
    ]
}

const ICON_SIZE: u32 = 16;

pub(crate) fn document(path: &Path, bytes: &[u8], icon: &Icon, fill: Fill) -> Result<String> {
    let font = coverage::open_font(path, bytes)?;
    let missing_outline = || Error::MissingOutline {
        path: path.to_owned(),
        name: icon.name.clone(),
    };
    let glyph = font
        .charmap()
        .and_then(|charmap| coverage::glyph(&charmap, icon))
        .ok_or_else(missing_outline)?;
    let mut builder = PathBuilder::default();
    font.outline(
        glyph,
        &font.location(axes(fill)),
        &mut OutlineScratch::new(),
        &mut builder,
    )
    .map_err(|_| missing_outline())?;
    let path_data = builder.finish();
    if path_data.0.is_empty() {
        return Err(missing_outline());
    }
    let em = font.units_per_em();
    Ok(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{ICON_SIZE}\" height=\"{ICON_SIZE}\" viewBox=\"0 -{em} {em} {em}\"><path d=\"{path_data}\"/></svg>\n"
    ))
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

impl Point {
    fn grid(self) -> (i64, i64) {
        (
            Coordinate(self.x).hundredths(),
            Coordinate(self.y).hundredths(),
        )
    }
}

enum Segment {
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
}

impl Segment {
    fn points(&self) -> impl Iterator<Item = Point> {
        let (first, second, end) = match *self {
            Segment::Line(end) => (None, None, end),
            Segment::Quad(control, end) => (Some(control), None, end),
            Segment::Cubic(first, second, end) => (Some(first), Some(second), end),
        };
        first.into_iter().chain(second).chain([end])
    }

    fn end(&self) -> Point {
        match *self {
            Segment::Line(end) | Segment::Quad(_, end) | Segment::Cubic(_, _, end) => end,
        }
    }
}

struct Contour {
    start: Point,
    segments: Vec<Segment>,
    closed: bool,
}

impl Contour {
    fn current(&self) -> Point {
        self.segments.last().map_or(self.start, Segment::end)
    }

    fn encloses_area(&self) -> bool {
        let origin = self.start.grid();
        let offsets = self.segments.iter().flat_map(Segment::points).map(|point| {
            let (x, y) = point.grid();
            (x - origin.0, y - origin.1)
        });
        let mut direction = None;
        for (x, y) in offsets {
            match direction {
                None if (x, y) != (0, 0) => direction = Some((x, y)),
                Some((dx, dy)) if dx * y != dy * x => return true,
                _ => {}
            }
        }
        false
    }
}

#[derive(Default)]
struct PathBuilder {
    contours: Vec<Contour>,
    open: Option<Contour>,
}

impl PathBuilder {
    fn push(&mut self, segment: Segment) {
        let Some(contour) = self.open.as_mut() else {
            return;
        };
        let from = contour.current().grid();
        if segment.points().all(|point| point.grid() == from) {
            return;
        }
        contour.segments.push(segment);
    }

    fn end_contour(&mut self) {
        if let Some(contour) = self.open.take()
            && contour.encloses_area()
        {
            self.contours.push(contour);
        }
    }

    fn finish(mut self) -> PathData {
        self.end_contour();
        PathData(self.contours)
    }
}

impl OutlineSink for PathBuilder {
    fn move_to(&mut self, x: f32, y: f32) {
        self.end_contour();
        self.open = Some(Contour {
            start: Point { x, y },
            segments: Vec::new(),
            closed: false,
        });
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.push(Segment::Line(Point { x, y }));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.push(Segment::Quad(Point { x: x1, y: y1 }, Point { x, y }));
    }

    fn cubic_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.push(Segment::Cubic(
            Point { x: x1, y: y1 },
            Point { x: x2, y: y2 },
            Point { x, y },
        ));
    }

    fn close(&mut self) {
        if let Some(contour) = self.open.as_mut() {
            contour.closed = true;
        }
        self.end_contour();
    }
}

struct PathData(Vec<Contour>);

impl fmt::Display for PathData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for contour in &self.0 {
            write!(f, "M{}", contour.start)?;
            for segment in &contour.segments {
                match segment {
                    Segment::Line(to) => write!(f, "L{to}")?,
                    Segment::Quad(control, to) => write!(f, "Q{control} {to}")?,
                    Segment::Cubic(first, second, to) => {
                        write!(f, "C{first} {second} {to}")?;
                    }
                }
            }
            if contour.closed {
                f.write_str("Z")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", Coordinate(self.x), Coordinate(-self.y))
    }
}

struct Coordinate(f32);

impl Coordinate {
    fn hundredths(&self) -> i64 {
        (self.0 * 100.0).round() as i64
    }
}

impl fmt::Display for Coordinate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let hundredths = self.hundredths();
        let sign = if hundredths < 0 { "-" } else { "" };
        let (whole, fraction) = (hundredths.abs() / 100, hundredths.abs() % 100);
        match fraction {
            0 => write!(f, "{sign}{whole}"),
            tenths if tenths % 10 == 0 => write!(f, "{sign}{whole}.{}", tenths / 10),
            _ => write!(f, "{sign}{whole}.{fraction:02}"),
        }
    }
}
