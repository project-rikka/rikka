use desk_layout::visualizer::Origin;
use rikka_types::Rect;
use rikka_ui::{PaintCtx, Quad};

use crate::widgets::visualizer::Plot;
use crate::widgets::visualizer::inks::{DOWNWARD, UPWARD};

const REST: f32 = 3.0;
const LEAST_BAR: f32 = 1.0;
const GLOW_SIGMA: f32 = 12.0;
const GLOW_ALPHA: f32 = 0.6;
const CAP_SHARE: f32 = 0.3;
const LEAST_CAP: f32 = 1.5;
const MOST_CAP: f32 = 4.0;
const SHOWN_ABOVE: f32 = 0.01;
const CELL_SHARE: f32 = 0.55;
const LEAST_CELL: f32 = 2.5;
const MOST_CELL: f32 = 10.0;
const CELL_GAP_SHARE: f32 = 0.4;
const MOST_CELLS: usize = 32;
const GHOST_ALPHA: f32 = 0.1;
const GHOST_BUDGET: usize = 2_400;

struct Columns {
    pitch: f32,
    bar: f32,
}

impl Columns {
    fn of(plot: &Plot<'_>) -> Columns {
        let pitch = plot.rect.width() / plot.values.len().max(1) as f32;
        Columns {
            pitch,
            bar: (pitch * plot.look.thickness).max(LEAST_BAR),
        }
    }

    fn x(&self, rect: Rect, index: usize) -> f32 {
        rect.x() + self.pitch * index as f32 + (self.pitch - self.bar) / 2.0
    }

    fn cap(&self) -> f32 {
        (self.bar * CAP_SHARE).clamp(LEAST_CAP, MOST_CAP)
    }
}

fn rounding(width: f32, tall: f32, roundness: f32) -> f32 {
    width.min(tall) / 2.0 * roundness
}

fn glow(ctx: &mut PaintCtx<'_>, rect: Rect, plot: &Plot<'_>, place: f32, level: f32) {
    let glow = plot.look.glow;
    ctx.draw_quad(
        Quad::new(rect)
            .fill(plot.inks.solid(place, level).scale_alpha(GLOW_ALPHA * glow))
            .blur(GLOW_SIGMA * glow),
    );
}

pub(super) fn bars(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>) {
    let rect = plot.rect;
    let columns = Columns::of(plot);
    let rest = columns.bar.min(REST).min(rect.height());
    let room = rect.height() - rest;
    let (origin, roundness) = (plot.look.origin, plot.look.roundness);
    let angle = match origin {
        Origin::Bottom => UPWARD,
        Origin::Top => DOWNWARD,
    };
    let bar_at = |index: usize, level: f32| {
        let tall = rest + room * level;
        let y = match origin {
            Origin::Bottom => rect.max_y() - tall,
            Origin::Top => rect.y(),
        };
        Rect::new(columns.x(rect, index), y, columns.bar, tall)
    };
    if plot.look.glow > 0.0 {
        for (index, level) in plot.values.iter().enumerate() {
            glow(ctx, bar_at(index, *level), plot, plot.place(index), *level);
        }
    }
    for (index, level) in plot.values.iter().enumerate() {
        let bar = bar_at(index, *level);
        ctx.draw_quad(
            Quad::new(bar)
                .fill(plot.inks.rising(plot.place(index), *level, angle))
                .radius(rounding(columns.bar, bar.height(), roundness)),
        );
    }
    let Some(peaks) = plot.peaks else {
        return;
    };
    let cap = columns.cap();
    for (index, (level, peak)) in plot.values.iter().zip(peaks).enumerate() {
        if *peak <= level + SHOWN_ABOVE {
            continue;
        }
        let reach = rest + room * peak;
        let y = match origin {
            Origin::Bottom => (rect.max_y() - reach).max(rect.y()),
            Origin::Top => (rect.y() + reach - cap).min(rect.max_y() - cap),
        };
        let color = plot.inks.solid(plot.place(index), *peak);
        ctx.draw_quad(
            Quad::new(Rect::new(columns.x(rect, index), y, columns.bar, cap))
                .fill(color.scale_alpha(plot.look.peaks))
                .radius(rounding(columns.bar, cap, roundness)),
        );
    }
}

pub(super) fn mirrored(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>) {
    let rect = plot.rect;
    let columns = Columns::of(plot);
    let middle = rect.center().y;
    let rest = columns.bar.min(REST).min(rect.height()) / 2.0;
    let room = rect.height() / 2.0 - rest;
    let roundness = plot.look.roundness;
    let bar_at = |index: usize, level: f32| {
        let half = rest + room * level;
        Rect::new(
            columns.x(rect, index),
            middle - half,
            columns.bar,
            half * 2.0,
        )
    };
    if plot.look.glow > 0.0 {
        for (index, level) in plot.values.iter().enumerate() {
            glow(ctx, bar_at(index, *level), plot, plot.place(index), *level);
        }
    }
    for (index, level) in plot.values.iter().enumerate() {
        let bar = bar_at(index, *level);
        ctx.draw_quad(
            Quad::new(bar)
                .fill(plot.inks.mirrored(plot.place(index), *level))
                .radius(rounding(columns.bar, bar.height(), roundness)),
        );
    }
    let Some(peaks) = plot.peaks else {
        return;
    };
    let cap = columns.cap();
    for (index, (level, peak)) in plot.values.iter().zip(peaks).enumerate() {
        if *peak <= level + SHOWN_ABOVE {
            continue;
        }
        let reach = (rest + room * peak).min(rect.height() / 2.0 - cap);
        let color = plot
            .inks
            .solid(plot.place(index), *peak)
            .scale_alpha(plot.look.peaks);
        let x = columns.x(rect, index);
        for y in [middle - reach - cap, middle + reach] {
            ctx.draw_quad(
                Quad::new(Rect::new(x, y, columns.bar, cap))
                    .fill(color)
                    .radius(rounding(columns.bar, cap, roundness)),
            );
        }
    }
}

pub(super) fn blocks(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>) {
    let rect = plot.rect;
    let columns = Columns::of(plot);
    let goal = (columns.bar * CELL_SHARE).clamp(LEAST_CELL, MOST_CELL);
    let gap = (goal * CELL_GAP_SHARE).max(1.0);
    let cells = (((rect.height() + gap) / (goal + gap)).floor() as usize).clamp(1, MOST_CELLS);
    let cell = (rect.height() - gap * (cells - 1) as f32) / cells as f32;
    let ghosts = plot.values.len() * cells <= GHOST_BUDGET;
    let radius = rounding(columns.bar, cell, plot.look.roundness);
    let origin = plot.look.origin;
    let cell_y = |row: usize| match origin {
        Origin::Bottom => rect.max_y() - (row + 1) as f32 * cell - row as f32 * gap,
        Origin::Top => rect.y() + row as f32 * (cell + gap),
    };
    for (index, level) in plot.values.iter().enumerate() {
        let place = plot.place(index);
        let x = columns.x(rect, index);
        let lit = ((level * cells as f32).round() as usize).min(cells);
        let peak = plot
            .peaks
            .and_then(|peaks| peaks.get(index))
            .map(|peak| ((peak * cells as f32).round() as usize).min(cells))
            .filter(|peak| *peak > lit);
        if plot.look.glow > 0.0 && lit > 0 {
            let tall = lit as f32 * (cell + gap) - gap;
            let y = match origin {
                Origin::Bottom => rect.max_y() - tall,
                Origin::Top => rect.y(),
            };
            glow(ctx, Rect::new(x, y, columns.bar, tall), plot, place, *level);
        }
        for row in 0..cells {
            let color = plot.inks.solid(place, (row as f32 + 0.5) / cells as f32);
            let shown = if row < lit {
                color
            } else if Some(row + 1) == peak {
                color.scale_alpha(plot.look.peaks.max(GHOST_ALPHA))
            } else if ghosts {
                color.scale_alpha(GHOST_ALPHA)
            } else {
                continue;
            };
            ctx.draw_quad(
                Quad::new(Rect::new(x, cell_y(row), columns.bar, cell))
                    .fill(shown)
                    .radius(radius),
            );
        }
    }
}
