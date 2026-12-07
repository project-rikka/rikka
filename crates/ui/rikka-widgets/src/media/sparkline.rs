use rikka_types::{Color, Point, Rect};
use rikka_ui::{Element, Layout, PaintCtx, Quad, Style, Styled, View, Widget, motion};

const LINE: f32 = 1.5;
const AREA_ALPHA: f32 = 0.16;
const LEAST: f32 = 0.02;
const BASELINE: f32 = 1.0;
const BASELINE_ALPHA: f32 = 0.18;
const DOT: f32 = 5.0;
const GRID_ALPHA: f32 = 0.06;
const FRAME: f32 = 1.0;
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
    dots: bool,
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
        dots: false,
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

    pub fn dots(mut self) -> Self {
        self.dots = true;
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

    fn points(
        &self,
        ctx: &mut PaintCtx<'_>,
        plot: Rect,
        run: Run<'_>,
        series: Series,
        lag: f32,
    ) -> Vec<Point> {
        let Run { departed, shown } = run;
        let (inset, pitch, start) = match self.dots {
            true => {
                let pitch = plot.width() / self.room as f32;
                (DOT / 2.0, pitch, plot.x() + pitch / 2.0)
            }
            false => {
                let inset = LINE / 2.0;
                let pitch = (plot.width() - inset * 2.0) / (self.room - 1) as f32;
                (inset, pitch, plot.x() + inset)
            }
        };
        let first = self.room.saturating_sub(shown.len()) as f32 + lag;
        let leftmost = first - departed.len() as f32;
        let reach = plot.height() - inset * 2.0;
        let heights = departed.iter().copied().chain(
            shown
                .iter()
                .enumerate()
                .map(|(index, value)| ctx.animate_curve((series, index), *value, motion::GLIDE)),
        );
        heights
            .enumerate()
            .map(|(slot, height)| {
                Point::new(
                    start + pitch * (leftmost + slot as f32),
                    plot.max_y() - inset - reach * height.max(LEAST),
                )
            })
            .collect()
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

    fn paint_area(ctx: &mut PaintCtx<'_>, plot: Rect, points: &[Point], color: Color) {
        let pitch = match points {
            [first, second, ..] => second.x - first.x,
            _ => return,
        };
        let area = color.scale_alpha(AREA_ALPHA);
        for point in points {
            let left = (point.x - pitch / 2.0).max(plot.x());
            let right = (point.x + pitch / 2.0).min(plot.max_x());
            ctx.draw_quad(
                Quad::new(Rect::new(
                    left,
                    point.y,
                    right - left,
                    plot.max_y() - point.y,
                ))
                .fill(area),
            );
        }
    }

    fn paint_line(ctx: &mut PaintCtx<'_>, points: &[Point], color: Color) {
        for pair in points.windows(2) {
            ctx.draw_segment(pair[0], pair[1], LINE, color);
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
            false => {
                ctx.draw_quad(
                    Quad::new(Rect::new(
                        bounds.x(),
                        bounds.max_y() - BASELINE,
                        bounds.width(),
                        BASELINE,
                    ))
                    .fill(self.color.scale_alpha(BASELINE_ALPHA)),
                );
                bounds
            }
        };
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
                let points = self.points(ctx, plot, under, Series::Under, lag);
                Self::paint_line(ctx, &points, color);
            }
            let points = self.points(ctx, plot, main, Series::Main, lag);
            if self.filled {
                Self::paint_area(ctx, plot, &points, self.color);
            }
            Self::paint_line(ctx, &points, self.color);
            if self.dots {
                for point in &points {
                    ctx.draw_circle(*point, DOT, self.color);
                }
            }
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
            && self.dots == other.dots
            && self.framed == other.framed
            && self.style == other.style
    }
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
