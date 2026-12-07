use std::f32::consts::PI;

use rikka_types::{Color, Gradient, Point, Rect};
use rikka_ui::{Element, Layout, PaintCtx, Quad, Style, Styled, View, Widget, motion};

const LINE: f32 = 1.5;
const AREA_ALPHA: f32 = 0.28;
const LEAST: f32 = 0.02;
const GRID_ALPHA: f32 = 0.06;
const FRAME: f32 = 1.0;
const BASELINE: f32 = 1.0;
const STEP: f32 = 2.0;
const MOST_PIECES: f32 = 240.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Grid {
    rows: usize,
    columns: usize,
}

#[derive(Clone, Debug, PartialEq)]
struct Under {
    values: Vec<f32>,
    color: Color,
}

#[must_use]
#[derive(Debug)]
pub struct Sparkline {
    values: Vec<f32>,
    room: usize,
    color: Color,
    under: Option<Under>,
    grid: Option<Grid>,
    filled: bool,
    framed: bool,
    style: Style,
}

pub fn sparkline(values: impl IntoIterator<Item = f32>, room: usize, color: Color) -> Sparkline {
    Sparkline {
        values: unit(values),
        room: room.max(2),
        color,
        under: None,
        grid: None,
        filled: true,
        framed: false,
        style: Style::default(),
    }
}

fn unit(values: impl IntoIterator<Item = f32>) -> Vec<f32> {
    values
        .into_iter()
        .map(|value| value.clamp(0.0, 1.0))
        .collect()
}

impl Sparkline {
    pub fn under(mut self, values: impl IntoIterator<Item = f32>, color: Color) -> Self {
        self.under = Some(Under {
            values: unit(values),
            color,
        });
        self
    }

    pub fn grid(mut self, rows: usize, columns: usize) -> Self {
        self.grid = Some(Grid { rows, columns });
        self
    }

    pub fn filled(mut self, filled: bool) -> Self {
        self.filled = filled;
        self
    }

    pub fn framed(mut self) -> Self {
        self.framed = true;
        self
    }

    fn curve(&self, ctx: &mut PaintCtx<'_>, plot: Rect, values: &[f32], key: u8) -> Monotone {
        let inset = LINE / 2.0;
        let pitch = (plot.width() - inset * 2.0) / (self.room - 1) as f32;
        let first = self.room.saturating_sub(values.len());
        let reach = plot.height() - inset * 2.0;
        let knots = values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let value = ctx.animate_curve((key, index), *value, motion::GLIDE);
                Point::new(
                    plot.x() + inset + pitch * (first + index) as f32,
                    plot.max_y() - inset - reach * value.max(LEAST),
                )
            })
            .collect();
        Monotone::through(knots)
    }

    fn paint_grid(&self, ctx: &mut PaintCtx<'_>, plot: Rect, grid: Grid) {
        let ink = ctx.env().text_color.scale_alpha(GRID_ALPHA);
        for row in 1..grid.rows {
            let y = (plot.max_y() - plot.height() * row as f32 / grid.rows as f32).round();
            ctx.draw_quad(Quad::new(Rect::new(plot.x(), y, plot.width(), BASELINE)).fill(ink));
        }
        for column in 1..grid.columns {
            let x = (plot.x() + plot.width() * column as f32 / grid.columns as f32).round();
            ctx.draw_quad(Quad::new(Rect::new(x, plot.y(), BASELINE, plot.height())).fill(ink));
        }
    }

    fn paint_area(ctx: &mut PaintCtx<'_>, plot: Rect, curve: &Monotone, color: Color) {
        let Some((start, end)) = curve.extent() else {
            return;
        };
        let pitch = ctx.snap(plot.width() / MOST_PIECES).max(1.0 / ctx.scale());
        let grid = ctx.snap_rect(plot).x();
        let first = ((start - grid) / pitch).floor() as i32;
        let last = ((end - grid) / pitch).ceil() as i32;
        let clear = color.scale_alpha(0.0);
        let mut tracer = curve.tracer();
        for column in first..last {
            let left = grid + column as f32 * pitch;
            let top = tracer.y_at(left + pitch / 2.0);
            let depth = plot.max_y() - top;
            if depth > 0.0 {
                let strength = AREA_ALPHA * depth / plot.height();
                ctx.draw_quad(
                    Quad::new(Rect::new(left, top, pitch, depth)).fill(Gradient::linear(
                        PI,
                        color.scale_alpha(strength),
                        clear,
                    )),
                );
            }
        }
    }

    fn paint_line(ctx: &mut PaintCtx<'_>, plot: Rect, curve: &Monotone, color: Color) {
        let mut samples = curve.samples((plot.width() / MOST_PIECES).max(STEP));
        let Some(mut from) = samples.next() else {
            return;
        };
        for to in samples {
            ctx.draw_segment(from, to, LINE, color);
            from = to;
        }
    }
}

impl Widget for Sparkline {
    type State = ();

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn paint(&self, (): &mut (), ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        if bounds.width() <= 0.0 || bounds.height() <= LINE {
            return;
        }
        let plot = match self.framed {
            true => {
                let palette = ctx.palette();
                ctx.draw_quad(
                    Quad::new(bounds)
                        .fill(palette.surface)
                        .stroke(FRAME, palette.outline),
                );
                bounds.inflate(-FRAME)
            }
            false => bounds,
        };
        if plot.width() <= LINE || plot.height() <= LINE {
            return;
        }
        if let Some(grid) = self.grid {
            self.paint_grid(ctx, plot, grid);
        }
        ctx.clipped(plot, |ctx| {
            if let Some(under) = &self.under {
                let curve = self.curve(ctx, plot, &under.values, 1);
                Self::paint_line(ctx, plot, &curve, under.color);
            }
            let curve = self.curve(ctx, plot, &self.values, 0);
            if self.filled {
                Self::paint_area(ctx, plot, &curve, self.color);
            }
            Self::paint_line(ctx, plot, &curve, self.color);
        });
    }

    fn same(&self, other: &Self) -> bool {
        self.values == other.values
            && self.room == other.room
            && self.color == other.color
            && self.under == other.under
            && self.grid == other.grid
            && self.filled == other.filled
            && self.framed == other.framed
            && self.style == other.style
    }
}

struct Monotone {
    knots: Vec<Point>,
    tangents: Vec<f32>,
}

impl Monotone {
    fn through(knots: Vec<Point>) -> Monotone {
        let secants: Vec<f32> = knots
            .windows(2)
            .map(|pair| (pair[1].y - pair[0].y) / (pair[1].x - pair[0].x))
            .collect();
        let tangents = (0..knots.len())
            .map(|index| match (index.checked_sub(1), secants.get(index)) {
                (Some(before), Some(after)) => steffen(secants[before], *after),
                (Some(before), None) => secants[before],
                (None, Some(after)) => *after,
                (None, None) => 0.0,
            })
            .collect();
        Monotone { knots, tangents }
    }

    fn extent(&self) -> Option<(f32, f32)> {
        match self.knots.as_slice() {
            [first, .., last] => Some((first.x, last.x)),
            _ => None,
        }
    }

    fn tracer(&self) -> Tracer<'_> {
        Tracer {
            curve: self,
            segment: 0,
        }
    }

    fn samples(&self, step: f32) -> impl Iterator<Item = Point> + '_ {
        self.extent().into_iter().flat_map(move |(start, end)| {
            let count = ((end - start) / step).ceil() as usize;
            let mut tracer = self.tracer();
            (0..=count).map(move |index| {
                let x = (start + step * index as f32).min(end);
                Point::new(x, tracer.y_at(x))
            })
        })
    }
}

struct Tracer<'a> {
    curve: &'a Monotone,
    segment: usize,
}

impl Tracer<'_> {
    fn y_at(&mut self, x: f32) -> f32 {
        let Monotone { knots, tangents } = self.curve;
        while self.segment + 2 < knots.len() && knots[self.segment + 1].x <= x {
            self.segment += 1;
        }
        let at = self.segment;
        let (left, right) = (knots[at], knots[at + 1]);
        let width = right.x - left.x;
        let t = ((x - left.x) / width).clamp(0.0, 1.0);
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * left.y
            + (t3 - 2.0 * t2 + t) * width * tangents[at]
            + (3.0 * t2 - 2.0 * t3) * right.y
            + (t3 - t2) * width * tangents[at + 1]
    }
}

fn steffen(before: f32, after: f32) -> f32 {
    if before * after <= 0.0 {
        return 0.0;
    }
    let mean = (before + after) / 2.0;
    before.signum() * before.abs().min(after.abs()).min(mean.abs() / 2.0) * 2.0
}

impl Styled for Sparkline {
    fn style_mut(&mut self) -> &mut Style {
        &mut self.style
    }
}

impl View for Sparkline {
    fn build(self) -> Element {
        Element::new(self)
    }
}
