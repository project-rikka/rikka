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

    fn points(&self, ctx: &mut PaintCtx<'_>, plot: Rect, values: &[f32], key: u8) -> Vec<Point> {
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
        let first = self.room.saturating_sub(values.len());
        let reach = plot.height() - inset * 2.0;
        values
            .iter()
            .enumerate()
            .map(|(index, value)| {
                let value = ctx.animate_curve((key, index), *value, motion::GLIDE);
                Point::new(
                    start + pitch * (first + index) as f32,
                    plot.max_y() - inset - reach * value.max(LEAST),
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
        ctx.clipped(plot, |ctx| {
            if let Some(under) = &self.under {
                let points = self.points(ctx, plot, &under.values, 1);
                Self::paint_line(ctx, &points, under.color);
            }
            let points = self.points(ctx, plot, &self.values, 0);
            if self.filled {
                Self::paint_area(ctx, plot, &points, self.color);
            }
            Self::paint_line(ctx, &points, self.color);
            match (self.dots, points.last()) {
                (true, _) => {
                    for point in &points {
                        ctx.draw_circle(*point, DOT, self.color);
                    }
                }
                (false, Some(last)) => ctx.draw_circle(*last, DOT, self.color),
                (false, None) => {}
            }
        });
    }

    fn same(&self, other: &Self) -> bool {
        self.values == other.values
            && self.room == other.room
            && self.color == other.color
            && self.under == other.under
            && self.grid == other.grid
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
