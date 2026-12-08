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
const FLOW: &str = "flow";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Series {
    Main,
    Under,
}

#[derive(Debug, Default)]
pub struct Flow {
    recorded: Option<u64>,
    main: Trail,
    under: Trail,
}

#[derive(Debug, Default)]
struct Trail {
    shown: Vec<f32>,
    departed: Vec<f32>,
}

#[derive(Clone, Copy)]
struct Run<'a> {
    departed: &'a [f32],
    shown: &'a [f32],
}

impl<'a> Run<'a> {
    fn still(shown: &'a [f32]) -> Self {
        Self {
            departed: &[],
            shown,
        }
    }
}

impl Trail {
    fn run(&self) -> Run<'_> {
        Run {
            departed: &self.departed,
            shown: &self.shown,
        }
    }

    fn advance(&mut self, ctx: &mut PaintCtx<'_>, series: Series, values: &[f32], arrived: usize) {
        if arrived > 0 {
            let dropped = (self.shown.len() + arrived)
                .saturating_sub(values.len())
                .min(self.shown.len());
            if dropped > 0 {
                for (index, value) in self.shown.iter().enumerate().skip(dropped) {
                    let height = ctx.animate_curve((series, index), *value, motion::GLIDE);
                    ctx.jump((series, index - dropped), height);
                }
                self.departed.extend_from_slice(&self.shown[..dropped]);
            }
            let kept = self.shown.len() - dropped;
            for (index, value) in values.iter().enumerate().skip(kept) {
                ctx.jump((series, index), *value);
            }
        }
        self.shown.clear();
        self.shown.extend_from_slice(values);
    }

    fn keep(&mut self, lag: f32) {
        let kept = lag.ceil() as usize;
        let excess = self.departed.len().saturating_sub(kept);
        self.departed.drain(..excess);
    }

    fn reset(&mut self, values: &[f32]) {
        self.departed.clear();
        self.shown.clear();
        self.shown.extend_from_slice(values);
    }
}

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
    rolling: Option<u64>,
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
        rolling: None,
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

    pub fn rolling(mut self, recorded: u64) -> Self {
        self.rolling = Some(recorded);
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

    fn under_values(&self) -> &[f32] {
        self.under.as_ref().map_or(&[], |under| &under.values)
    }

    fn lag(&self, flow: &mut Flow, ctx: &mut PaintCtx<'_>, recorded: u64) -> f32 {
        let arrived = flow
            .recorded
            .replace(recorded)
            .and_then(|seen| recorded.checked_sub(seen))
            .and_then(|arrived| usize::try_from(arrived).ok())
            .filter(|arrived| *arrived <= self.room)
            .filter(|_| self.values.len() >= flow.main.shown.len());
        let Some(arrived) = arrived else {
            ctx.jump(FLOW, 0.0_f32);
            flow.main.reset(&self.values);
            flow.under.reset(self.under_values());
            return 0.0;
        };
        ctx.shift(FLOW, arrived as f32);
        flow.main.advance(ctx, Series::Main, &self.values, arrived);
        flow.under
            .advance(ctx, Series::Under, self.under_values(), arrived);
        let lag = ctx.animate_curve(FLOW, 0.0_f32, motion::GLIDE);
        flow.main.keep(lag);
        flow.under.keep(lag);
        lag
    }

    fn curve(
        &self,
        ctx: &mut PaintCtx<'_>,
        plot: Rect,
        run: Run<'_>,
        series: Series,
        lag: f32,
    ) -> Monotone {
        let Run { departed, shown } = run;
        let inset = LINE / 2.0;
        let pitch = (plot.width() - inset * 2.0) / (self.room - 1) as f32;
        let first = self.room.saturating_sub(shown.len()) as f32 + lag;
        let leftmost = first - departed.len() as f32;
        let reach = plot.height() - inset * 2.0;
        let heights = departed.iter().copied().chain(
            shown
                .iter()
                .enumerate()
                .map(|(index, value)| ctx.animate_curve((series, index), *value, motion::GLIDE)),
        );
        let knots = heights
            .enumerate()
            .map(|(slot, height)| {
                Point::new(
                    plot.x() + inset + pitch * (leftmost + slot as f32),
                    plot.max_y() - inset - reach * height.max(LEAST),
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
        let (start, end) = (start.max(plot.x()), end.min(plot.max_x()));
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
    type State = Flow;

    fn layout(&self) -> Layout {
        Layout::DEFAULT.with(&self.style)
    }

    fn paint(&self, flow: &mut Flow, ctx: &mut PaintCtx<'_>) {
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
        let (lag, main, under) = match self.rolling {
            Some(recorded) => {
                let lag = self.lag(flow, ctx, recorded);
                (lag, flow.main.run(), flow.under.run())
            }
            None => (
                0.0,
                Run::still(&self.values),
                Run::still(self.under_values()),
            ),
        };
        ctx.clipped(plot, |ctx| {
            if let Some(color) = self.under.as_ref().map(|under| under.color) {
                let curve = self.curve(ctx, plot, under, Series::Under, lag);
                Self::paint_line(ctx, plot, &curve, color);
            }
            let curve = self.curve(ctx, plot, main, Series::Main, lag);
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
            && self.rolling == other.rolling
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
