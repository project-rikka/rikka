use desk_layout::visualizer::Origin;
use rikka_types::{Color, Point, Rect};
use rikka_ui::{PaintCtx, Quad};
use rikka_widgets::Monotone;

use crate::widgets::visualizer::inks::{DOWNWARD, Inks, UPWARD};
use crate::widgets::visualizer::{Look, Plot, halo};

const LEAST_LINE: f32 = 1.0;
const LINE_REACH: f32 = 5.0;
const MOST_SAMPLES: f32 = 320.0;
const LEAST_STEP: f32 = 2.0;
const MOST_COLUMNS: f32 = 240.0;
const FILL_ALPHA: f32 = 0.45;
const FILL_FADE: f32 = 0.06;
const PEAK_ALPHA: f32 = 0.5;
const PEAK_LINE: f32 = 1.0;
const SECOND_ALPHA: f32 = 0.75;

pub(super) struct Trace<'a> {
    pub(super) rect: Rect,
    pub(super) left: &'a [f32],
    pub(super) right: Option<&'a [f32]>,
    pub(super) inks: &'a Inks,
    pub(super) look: Look,
}

fn line_width(look: Look) -> f32 {
    LEAST_LINE + look.thickness * LINE_REACH
}

fn stroke(
    ctx: &mut PaintCtx<'_>,
    points: &[Point],
    width: f32,
    glow: f32,
    color: impl Fn(Point) -> Color,
) {
    let tint = |from: Point, to: Point| color((from + to) * 0.5);
    if glow > 0.0 {
        for pair in points.windows(2) {
            halo(ctx, (pair[0], pair[1]), width, glow, tint(pair[0], pair[1]));
        }
    }
    for pair in points.windows(2) {
        ctx.draw_segment(pair[0], pair[1], width, tint(pair[0], pair[1]));
    }
}

fn column_pitch(ctx: &PaintCtx<'_>, rect: Rect) -> f32 {
    ctx.snap(rect.width() / MOST_COLUMNS).max(1.0 / ctx.scale())
}

struct Frame {
    rect: Rect,
    inset: f32,
    reach: f32,
    origin: Origin,
}

impl Frame {
    fn y(&self, level: f32) -> f32 {
        match self.origin {
            Origin::Bottom => self.rect.max_y() - self.inset - self.reach * level,
            Origin::Top => self.rect.y() + self.inset + self.reach * level,
        }
    }

    fn level(&self, y: f32) -> f32 {
        let from_base = match self.origin {
            Origin::Bottom => self.rect.max_y() - self.inset - y,
            Origin::Top => y - self.rect.y() - self.inset,
        };
        (from_base / self.reach).clamp(0.0, 1.0)
    }

    fn place(&self, x: f32) -> f32 {
        ((x - self.rect.x()) / self.rect.width()).clamp(0.0, 1.0)
    }

    fn curve(&self, levels: &[f32]) -> Monotone {
        let pitch = self.rect.width() / levels.len().max(1) as f32;
        let (Some(first), Some(last)) = (levels.first(), levels.last()) else {
            return Monotone::through(Vec::new());
        };
        let knots = std::iter::once(Point::new(self.rect.x(), self.y(*first)))
            .chain(levels.iter().enumerate().map(|(index, level)| {
                Point::new(self.rect.x() + pitch * (index as f32 + 0.5), self.y(*level))
            }))
            .chain(std::iter::once(Point::new(
                self.rect.max_x(),
                self.y(*last),
            )))
            .collect();
        Monotone::through(knots)
    }
}

pub(super) fn curve(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>) {
    let width = line_width(plot.look);
    let frame = Frame {
        rect: plot.rect,
        inset: width / 2.0,
        reach: (plot.rect.height() - width).max(1.0),
        origin: plot.look.origin,
    };
    let curve = frame.curve(plot.values);
    let step = (plot.rect.width() / MOST_SAMPLES).max(LEAST_STEP);
    if plot.look.fill > 0.0 {
        fill_under(ctx, &frame, &curve, plot.inks, plot.look.fill);
    }
    if let Some(peaks) = plot.peaks {
        let points: Vec<Point> = frame.curve(peaks).samples(step).collect();
        stroke(ctx, &points, PEAK_LINE, 0.0, |point| {
            plot.inks
                .solid(frame.place(point.x), frame.level(point.y))
                .scale_alpha(PEAK_ALPHA * plot.look.peaks)
        });
    }
    let points: Vec<Point> = curve.samples(step).collect();
    stroke(ctx, &points, width, plot.look.glow, |point| {
        plot.inks.solid(frame.place(point.x), frame.level(point.y))
    });
}

fn fill_under(ctx: &mut PaintCtx<'_>, frame: &Frame, curve: &Monotone, inks: &Inks, presence: f32) {
    let rect = frame.rect;
    let pitch = column_pitch(ctx, rect);
    let angle = match frame.origin {
        Origin::Bottom => UPWARD,
        Origin::Top => DOWNWARD,
    };
    let mut tracer = curve.tracer();
    let columns = (rect.width() / pitch).ceil() as usize;
    for column in 0..columns {
        let left = rect.x() + pitch * column as f32;
        let middle = (left + pitch / 2.0).min(rect.max_x());
        let y = tracer.y_at(middle);
        let (top, depth) = match frame.origin {
            Origin::Bottom => (y, rect.max_y() - y),
            Origin::Top => (rect.y(), y - rect.y()),
        };
        if depth <= 0.0 {
            continue;
        }
        let ink = inks.column(
            frame.place(middle),
            frame.level(y),
            angle,
            (FILL_FADE * presence, FILL_ALPHA * presence),
        );
        ctx.draw_quad(
            Quad::new(Rect::new(left, top, pitch.min(rect.max_x() - left), depth)).fill(ink),
        );
    }
}

pub(super) fn scope(ctx: &mut PaintCtx<'_>, trace: &Trace<'_>) {
    let rect = trace.rect;
    let width = line_width(trace.look);
    let middle = rect.center().y;
    let half = (rect.height() / 2.0 - width / 2.0).max(1.0);
    let place = |x: f32| ((x - rect.x()) / rect.width()).clamp(0.0, 1.0);
    let level = |y: f32| ((middle - y).abs() / half).clamp(0.0, 1.0);
    let points_of = |samples: &[f32]| -> Vec<Point> {
        let last = samples.len().saturating_sub(1).max(1) as f32;
        samples
            .iter()
            .enumerate()
            .map(|(index, sample)| {
                Point::new(
                    rect.x() + rect.width() * index as f32 / last,
                    middle - sample * half,
                )
            })
            .collect()
    };
    let left = points_of(trace.left);
    if trace.look.fill > 0.0 {
        fill_around(
            ctx,
            (rect, middle, half),
            &left,
            trace.inks,
            trace.look.fill,
        );
    }
    if let Some(right) = trace.right {
        let right = points_of(right);
        stroke(ctx, &right, width, trace.look.glow, |point| {
            trace
                .inks
                .solid(1.0 - place(point.x), level(point.y))
                .scale_alpha(SECOND_ALPHA)
        });
    }
    stroke(ctx, &left, width, trace.look.glow, |point| {
        trace.inks.solid(place(point.x), level(point.y))
    });
}

fn fill_around(
    ctx: &mut PaintCtx<'_>,
    (rect, middle, half): (Rect, f32, f32),
    points: &[Point],
    inks: &Inks,
    presence: f32,
) {
    let pitch = rect.width() / points.len().max(1) as f32;
    for point in points {
        let depth = (point.y - middle).abs();
        if depth < 0.5 {
            continue;
        }
        let (top, angle) = match point.y < middle {
            true => (point.y, UPWARD),
            false => (middle, DOWNWARD),
        };
        let place = ((point.x - rect.x()) / rect.width()).clamp(0.0, 1.0);
        let alphas = (FILL_FADE * presence, FILL_ALPHA * presence);
        let ink = inks.column(place, depth / half, angle, alphas);
        let left = (point.x - pitch / 2.0).max(rect.x());
        let right = (point.x + pitch / 2.0).min(rect.max_x());
        ctx.draw_quad(Quad::new(Rect::new(left, top, right - left, depth)).fill(ink));
    }
}
