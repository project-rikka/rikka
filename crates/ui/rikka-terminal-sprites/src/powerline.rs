use rikka_types::Point;
use rikka_vector::{CIRCLE_CONTROL, Path, Result};

use crate::boxes::overshot;
use crate::pen::Pen;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Facing {
    Right,
    Left,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Corner {
    LowerLeft,
    LowerRight,
    UpperLeft,
    UpperRight,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Diagonal {
    Falling,
    Rising,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Separator {
    Triangle(Facing),
    Chevron(Facing),
    HalfCircle(Facing),
    Arc(Facing),
    Wedge(Corner),
    Slash(Diagonal),
}

impl Separator {
    pub(crate) fn of(glyph: char) -> Option<Separator> {
        Some(match glyph {
            '\u{e0b0}' => Separator::Triangle(Facing::Right),
            '\u{e0b1}' => Separator::Chevron(Facing::Right),
            '\u{e0b2}' => Separator::Triangle(Facing::Left),
            '\u{e0b3}' => Separator::Chevron(Facing::Left),
            '\u{e0b4}' => Separator::HalfCircle(Facing::Right),
            '\u{e0b5}' => Separator::Arc(Facing::Right),
            '\u{e0b6}' => Separator::HalfCircle(Facing::Left),
            '\u{e0b7}' => Separator::Arc(Facing::Left),
            '\u{e0b8}' => Separator::Wedge(Corner::LowerLeft),
            '\u{e0b9}' | '\u{e0bf}' => Separator::Slash(Diagonal::Falling),
            '\u{e0ba}' => Separator::Wedge(Corner::LowerRight),
            '\u{e0bb}' | '\u{e0bd}' => Separator::Slash(Diagonal::Rising),
            '\u{e0bc}' => Separator::Wedge(Corner::UpperLeft),
            '\u{e0be}' => Separator::Wedge(Corner::UpperRight),
            _ => return None,
        })
    }

    pub(crate) fn draw(self, pen: &mut Pen) -> Result<()> {
        let (width, height, light) = (pen.width(), pen.height(), pen.light());
        let at = Point::new;
        let middle = height / 2.0;
        match self {
            Separator::Triangle(facing) => {
                let (base, tip) = ends(facing, width);
                pen.polygon(&[at(base, 0.0), at(tip, middle), at(base, height)])
            }
            Separator::Chevron(facing) => {
                let (base, tip) = ends(facing, width);
                let inset = light / 2.0 * stroke_side(facing);
                let mut path = Path::new();
                path.move_to(at(base + inset, -light));
                path.line_to(at(tip - inset, middle));
                path.line_to(at(base + inset, height + light));
                pen.stroke(&path, light)
            }
            Separator::HalfCircle(facing) => {
                let (base, tip) = ends(facing, width);
                pen.fill(&half_ellipse(base, tip, height))
            }
            Separator::Arc(facing) => {
                let (base, tip) = ends(facing, width);
                let inset = light / 2.0 * stroke_side(facing);
                pen.stroke(&half_ellipse_outline(base, tip - inset, height), light)
            }
            Separator::Wedge(corner) => {
                let corners = match corner {
                    Corner::LowerLeft => [at(0.0, 0.0), at(width, height), at(0.0, height)],
                    Corner::LowerRight => [at(width, 0.0), at(width, height), at(0.0, height)],
                    Corner::UpperLeft => [at(0.0, 0.0), at(width, 0.0), at(0.0, height)],
                    Corner::UpperRight => [at(0.0, 0.0), at(width, 0.0), at(width, height)],
                };
                pen.polygon(&corners)
            }
            Separator::Slash(diagonal) => {
                let (from, to) = match diagonal {
                    Diagonal::Falling => (at(0.0, 0.0), at(width, height)),
                    Diagonal::Rising => (at(0.0, height), at(width, 0.0)),
                };
                let (from, to) = overshot(from, to, light);
                let mut path = Path::new();
                path.move_to(from);
                path.line_to(to);
                pen.stroke(&path, light)
            }
        }
    }
}

fn ends(facing: Facing, width: f32) -> (f32, f32) {
    match facing {
        Facing::Right => (0.0, width),
        Facing::Left => (width, 0.0),
    }
}

fn stroke_side(facing: Facing) -> f32 {
    match facing {
        Facing::Right => 1.0,
        Facing::Left => -1.0,
    }
}

fn half_ellipse(base: f32, tip: f32, height: f32) -> Path {
    let mut path = half_ellipse_outline(base, tip, height);
    path.close();
    path
}

fn half_ellipse_outline(base: f32, tip: f32, height: f32) -> Path {
    let at = Point::new;
    let middle = height / 2.0;
    let reach = (tip - base) * CIRCLE_CONTROL;
    let rise = middle * CIRCLE_CONTROL;
    let mut path = Path::new();
    path.move_to(at(base, 0.0));
    path.cubic_to(
        at(base + reach, 0.0),
        at(tip, middle - rise),
        at(tip, middle),
    );
    path.cubic_to(
        at(tip, middle + rise),
        at(base + reach, height),
        at(base, height),
    );
    path
}
