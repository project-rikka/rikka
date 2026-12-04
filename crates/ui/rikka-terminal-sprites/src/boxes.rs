use rikka_types::Point;
use rikka_vector::{CIRCLE_CONTROL, Path, Result};

use crate::pen::Pen;

const DASH_GAP: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Weight {
    None,
    Light,
    Heavy,
    Double,
}

use Weight::{Double as D, Heavy as H, Light as L, None as N};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Arms {
    up: Weight,
    right: Weight,
    down: Weight,
    left: Weight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Corner {
    DownRight,
    DownLeft,
    UpLeft,
    UpRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Slant {
    Rising,
    Falling,
    Crossed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Line {
    Arms(Arms),
    Dashed {
        weight: Weight,
        axis: Axis,
        dashes: u8,
    },
    Arc(Corner),
    Diagonal(Slant),
}

const fn arms(up: Weight, right: Weight, down: Weight, left: Weight) -> Line {
    Line::Arms(Arms {
        up,
        right,
        down,
        left,
    })
}

const fn dashed(weight: Weight, axis: Axis, dashes: u8) -> Line {
    Line::Dashed {
        weight,
        axis,
        dashes,
    }
}

impl Line {
    pub(crate) fn of(glyph: char) -> Option<Line> {
        use Axis::{Horizontal as X, Vertical as Y};
        Some(match glyph {
            '─' => arms(N, L, N, L),
            '━' => arms(N, H, N, H),
            '│' => arms(L, N, L, N),
            '┃' => arms(H, N, H, N),
            '┄' => dashed(L, X, 3),
            '┅' => dashed(H, X, 3),
            '┆' => dashed(L, Y, 3),
            '┇' => dashed(H, Y, 3),
            '┈' => dashed(L, X, 4),
            '┉' => dashed(H, X, 4),
            '┊' => dashed(L, Y, 4),
            '┋' => dashed(H, Y, 4),
            '┌' => arms(N, L, L, N),
            '┍' => arms(N, H, L, N),
            '┎' => arms(N, L, H, N),
            '┏' => arms(N, H, H, N),
            '┐' => arms(N, N, L, L),
            '┑' => arms(N, N, L, H),
            '┒' => arms(N, N, H, L),
            '┓' => arms(N, N, H, H),
            '└' => arms(L, L, N, N),
            '┕' => arms(L, H, N, N),
            '┖' => arms(H, L, N, N),
            '┗' => arms(H, H, N, N),
            '┘' => arms(L, N, N, L),
            '┙' => arms(L, N, N, H),
            '┚' => arms(H, N, N, L),
            '┛' => arms(H, N, N, H),
            '├' => arms(L, L, L, N),
            '┝' => arms(L, H, L, N),
            '┞' => arms(H, L, L, N),
            '┟' => arms(L, L, H, N),
            '┠' => arms(H, L, H, N),
            '┡' => arms(H, H, L, N),
            '┢' => arms(L, H, H, N),
            '┣' => arms(H, H, H, N),
            '┤' => arms(L, N, L, L),
            '┥' => arms(L, N, L, H),
            '┦' => arms(H, N, L, L),
            '┧' => arms(L, N, H, L),
            '┨' => arms(H, N, H, L),
            '┩' => arms(H, N, L, H),
            '┪' => arms(L, N, H, H),
            '┫' => arms(H, N, H, H),
            '┬' => arms(N, L, L, L),
            '┭' => arms(N, L, L, H),
            '┮' => arms(N, H, L, L),
            '┯' => arms(N, H, L, H),
            '┰' => arms(N, L, H, L),
            '┱' => arms(N, L, H, H),
            '┲' => arms(N, H, H, L),
            '┳' => arms(N, H, H, H),
            '┴' => arms(L, L, N, L),
            '┵' => arms(L, L, N, H),
            '┶' => arms(L, H, N, L),
            '┷' => arms(L, H, N, H),
            '┸' => arms(H, L, N, L),
            '┹' => arms(H, L, N, H),
            '┺' => arms(H, H, N, L),
            '┻' => arms(H, H, N, H),
            '┼' => arms(L, L, L, L),
            '┽' => arms(L, L, L, H),
            '┾' => arms(L, H, L, L),
            '┿' => arms(L, H, L, H),
            '╀' => arms(H, L, L, L),
            '╁' => arms(L, L, H, L),
            '╂' => arms(H, L, H, L),
            '╃' => arms(H, L, L, H),
            '╄' => arms(H, H, L, L),
            '╅' => arms(L, L, H, H),
            '╆' => arms(L, H, H, L),
            '╇' => arms(H, H, L, H),
            '╈' => arms(L, H, H, H),
            '╉' => arms(H, L, H, H),
            '╊' => arms(H, H, H, L),
            '╋' => arms(H, H, H, H),
            '╌' => dashed(L, X, 2),
            '╍' => dashed(H, X, 2),
            '╎' => dashed(L, Y, 2),
            '╏' => dashed(H, Y, 2),
            '═' => arms(N, D, N, D),
            '║' => arms(D, N, D, N),
            '╒' => arms(N, D, L, N),
            '╓' => arms(N, L, D, N),
            '╔' => arms(N, D, D, N),
            '╕' => arms(N, N, L, D),
            '╖' => arms(N, N, D, L),
            '╗' => arms(N, N, D, D),
            '╘' => arms(L, D, N, N),
            '╙' => arms(D, L, N, N),
            '╚' => arms(D, D, N, N),
            '╛' => arms(L, N, N, D),
            '╜' => arms(D, N, N, L),
            '╝' => arms(D, N, N, D),
            '╞' => arms(L, D, L, N),
            '╟' => arms(D, L, D, N),
            '╠' => arms(D, D, D, N),
            '╡' => arms(L, N, L, D),
            '╢' => arms(D, N, D, L),
            '╣' => arms(D, N, D, D),
            '╤' => arms(N, D, L, D),
            '╥' => arms(N, L, D, L),
            '╦' => arms(N, D, D, D),
            '╧' => arms(L, D, N, D),
            '╨' => arms(D, L, N, L),
            '╩' => arms(D, D, N, D),
            '╪' => arms(L, D, L, D),
            '╫' => arms(D, L, D, L),
            '╬' => arms(D, D, D, D),
            '╭' => Line::Arc(Corner::DownRight),
            '╮' => Line::Arc(Corner::DownLeft),
            '╯' => Line::Arc(Corner::UpLeft),
            '╰' => Line::Arc(Corner::UpRight),
            '╱' => Line::Diagonal(Slant::Rising),
            '╲' => Line::Diagonal(Slant::Falling),
            '╳' => Line::Diagonal(Slant::Crossed),
            '╴' => arms(N, N, N, L),
            '╵' => arms(L, N, N, N),
            '╶' => arms(N, L, N, N),
            '╷' => arms(N, N, L, N),
            '╸' => arms(N, N, N, H),
            '╹' => arms(H, N, N, N),
            '╺' => arms(N, H, N, N),
            '╻' => arms(N, N, H, N),
            '╼' => arms(N, H, N, L),
            '╽' => arms(L, N, H, N),
            '╾' => arms(N, L, N, H),
            '╿' => arms(H, N, L, N),
            _ => return None,
        })
    }

    pub(crate) fn draw(self, pen: &mut Pen) -> Result<()> {
        match self {
            Line::Arms(arms) => {
                arms.draw(pen);
                Ok(())
            }
            Line::Dashed {
                weight,
                axis,
                dashes,
            } => {
                draw_dashes(pen, weight, axis, dashes);
                Ok(())
            }
            Line::Arc(corner) => draw_arc(pen, corner),
            Line::Diagonal(slant) => draw_diagonal(pen, slant),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Band {
    start: f32,
    end: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Start,
    End,
}

impl Band {
    fn inner(self, side: Side) -> f32 {
        match side {
            Side::Start => self.end,
            Side::End => self.start,
        }
    }
}

struct Bands {
    light: Band,
    heavy: Band,
    low: Band,
    high: Band,
}

impl Bands {
    fn new(extent: f32, light: f32, heavy: f32) -> Bands {
        let at = ((extent - light) / 2.0).floor();
        let heavy_at = ((extent - heavy) / 2.0).floor();
        Bands {
            light: Band {
                start: at,
                end: at + light,
            },
            heavy: Band {
                start: heavy_at,
                end: heavy_at + heavy,
            },
            low: Band {
                start: at - light,
                end: at,
            },
            high: Band {
                start: at + light,
                end: at + 2.0 * light,
            },
        }
    }

    fn single(&self, weight: Weight) -> Option<Band> {
        match weight {
            Weight::Light => Some(self.light),
            Weight::Heavy => Some(self.heavy),
            Weight::None | Weight::Double => None,
        }
    }

    fn near(&self, side: Side) -> f32 {
        match side {
            Side::Start => self.low.end,
            Side::End => self.high.start,
        }
    }

    fn far(&self, side: Side) -> f32 {
        match side {
            Side::Start => self.high.end,
            Side::End => self.low.start,
        }
    }

    fn single_reach(&self, side: Side, opposite: Weight, before: Weight, after: Weight) -> f32 {
        if opposite != Weight::None {
            return self.light.inner(side);
        }
        match (before, after) {
            (Weight::None, Weight::None) => self.light.inner(side),
            (Weight::Double, Weight::Double) => self.near(side),
            (Weight::Double, _) | (_, Weight::Double) => self.far(side),
            _ => {
                let bands = [before, after].map(|weight| self.single(weight));
                let reaches = bands.into_iter().flatten().map(|band| band.inner(side));
                match side {
                    Side::Start => reaches.fold(f32::MIN, f32::max),
                    Side::End => reaches.fold(f32::MAX, f32::min),
                }
            }
        }
    }

    fn double_reach(&self, side: Side, near: Weight, far: Weight) -> f32 {
        if near == Weight::Double {
            return self.near(side);
        }
        if let Some(band) = self.single(near) {
            return band.inner(side);
        }
        if far == Weight::Double {
            return self.far(side);
        }
        self.single(far).unwrap_or(self.light).inner(side)
    }
}

struct Arm {
    side: Side,
    weight: Weight,
    opposite: Weight,
    before: Weight,
    after: Weight,
}

impl Arm {
    fn strokes(&self, across: &Bands, along: &Bands) -> [Option<(Band, f32)>; 2] {
        let Arm {
            side,
            weight,
            opposite,
            before,
            after,
        } = *self;
        match weight {
            Weight::None => [None, None],
            Weight::Light | Weight::Heavy => [
                across
                    .single(weight)
                    .map(|band| (band, along.single_reach(side, opposite, before, after))),
                None,
            ],
            Weight::Double => [
                Some((across.low, along.double_reach(side, before, after))),
                Some((across.high, along.double_reach(side, after, before))),
            ],
        }
    }
}

fn span(side: Side, reach: f32, extent: f32) -> (f32, f32) {
    match side {
        Side::Start => (0.0, reach),
        Side::End => (reach, extent),
    }
}

impl Arms {
    fn draw(self, pen: &mut Pen) {
        let (width, height) = (pen.width(), pen.height());
        let columns = Bands::new(width, pen.light(), pen.heavy());
        let rows = Bands::new(height, pen.light(), pen.heavy());
        let horizontal = [
            (Side::Start, self.left, self.right),
            (Side::End, self.right, self.left),
        ];
        for (side, weight, opposite) in horizontal {
            let arm = Arm {
                side,
                weight,
                opposite,
                before: self.up,
                after: self.down,
            };
            for (band, reach) in arm.strokes(&rows, &columns).into_iter().flatten() {
                let (left, right) = span(side, reach, width);
                pen.rect(left, band.start, right, band.end);
            }
        }
        let vertical = [
            (Side::Start, self.up, self.down),
            (Side::End, self.down, self.up),
        ];
        for (side, weight, opposite) in vertical {
            let arm = Arm {
                side,
                weight,
                opposite,
                before: self.left,
                after: self.right,
            };
            for (band, reach) in arm.strokes(&columns, &rows).into_iter().flatten() {
                let (top, bottom) = span(side, reach, height);
                pen.rect(band.start, top, band.end, bottom);
            }
        }
    }
}

fn draw_dashes(pen: &mut Pen, weight: Weight, axis: Axis, dashes: u8) {
    let (width, height) = (pen.width(), pen.height());
    let (along, across) = match axis {
        Axis::Horizontal => (width, height),
        Axis::Vertical => (height, width),
    };
    let Some(band) = Bands::new(across, pen.light(), pen.heavy()).single(weight) else {
        return;
    };
    let segment = along / f32::from(dashes);
    let gap = (segment * DASH_GAP).round().max(1.0);
    for dash in 0..dashes {
        let start = (f32::from(dash) * segment + gap / 2.0).round();
        let end = (f32::from(dash + 1) * segment - gap / 2.0).round();
        match axis {
            Axis::Horizontal => pen.rect(start, band.start, end, band.end),
            Axis::Vertical => pen.rect(band.start, start, band.end, end),
        }
    }
}

fn draw_arc(pen: &mut Pen, corner: Corner) -> Result<()> {
    let (width, height, light) = (pen.width(), pen.height(), pen.light());
    let columns = Bands::new(width, light, pen.heavy());
    let rows = Bands::new(height, light, pen.heavy());
    let center = Point::new(
        (columns.light.start + columns.light.end) / 2.0,
        (rows.light.start + rows.light.end) / 2.0,
    );
    let (toward_x, toward_y) = match corner {
        Corner::DownRight => (1.0, 1.0),
        Corner::DownLeft => (-1.0, 1.0),
        Corner::UpLeft => (-1.0, -1.0),
        Corner::UpRight => (1.0, -1.0),
    };
    let room_x = if toward_x > 0.0 {
        width - center.x
    } else {
        center.x
    };
    let room_y = if toward_y > 0.0 {
        height - center.y
    } else {
        center.y
    };
    let radius = (room_x.min(room_y) - light).max(0.0);
    let bend = radius * (1.0 - CIRCLE_CONTROL);
    let edge_x = if toward_x > 0.0 {
        width + light
    } else {
        -light
    };
    let edge_y = if toward_y > 0.0 {
        height + light
    } else {
        -light
    };

    let mut path = Path::new();
    path.move_to(Point::new(edge_x, center.y));
    path.line_to(Point::new(center.x + toward_x * radius, center.y));
    path.cubic_to(
        Point::new(center.x + toward_x * bend, center.y),
        Point::new(center.x, center.y + toward_y * bend),
        Point::new(center.x, center.y + toward_y * radius),
    );
    path.line_to(Point::new(center.x, edge_y));
    pen.stroke(&path, light)
}

fn draw_diagonal(pen: &mut Pen, slant: Slant) -> Result<()> {
    let (width, height, light) = (pen.width(), pen.height(), pen.light());
    let rising = (Point::new(0.0, height), Point::new(width, 0.0));
    let falling = (Point::new(0.0, 0.0), Point::new(width, height));
    let lines = match slant {
        Slant::Rising => [Some(rising), None],
        Slant::Falling => [Some(falling), None],
        Slant::Crossed => [Some(rising), Some(falling)],
    };
    let mut path = Path::new();
    for (from, to) in lines.into_iter().flatten() {
        let (from, to) = overshot(from, to, light);
        path.move_to(from);
        path.line_to(to);
    }
    pen.stroke(&path, light)
}

pub(crate) fn overshot(from: Point, to: Point, by: f32) -> (Point, Point) {
    let length = from.distance(to);
    if length <= 0.0 {
        return (from, to);
    }
    let step = Point::new((to.x - from.x) / length * by, (to.y - from.y) / length * by);
    (
        Point::new(from.x - step.x, from.y - step.y),
        Point::new(to.x + step.x, to.y + step.y),
    )
}
