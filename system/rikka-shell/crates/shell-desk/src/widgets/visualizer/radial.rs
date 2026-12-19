use std::f32::consts::{FRAC_PI_2, TAU};

use rikka_types::{Point, Rect};
use rikka_ui::{ImageSource, PaintCtx, Ring, Sprite};

use crate::widgets::visualizer::{Plot, halo};

const PADDING: f32 = 2.0;
const INNER: f32 = 0.42;
const GAP: f32 = 3.0;
const LEAST_WIDTH: f32 = 1.0;
const MOST_WIDTH: f32 = 16.0;
const PULSE: f32 = 0.08;
const RING: f32 = 1.5;
const RING_ALPHA: f32 = 0.45;
const PEAK_DOT: f32 = 0.9;
const SHOWN_ABOVE: f32 = 0.01;

pub(super) struct Center<'a> {
    pub(super) cover: Option<&'a ImageSource>,
    pub(super) turn: f32,
    pub(super) pulse: f32,
}

pub(super) fn radial(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>) {
    let rect = plot.rect;
    let middle = rect.center();
    let outer = rect.width().min(rect.height()) / 2.0 - PADDING;
    if outer <= GAP * 2.0 {
        return;
    }
    let inner = outer * INNER;
    let count = plot.values.len().max(1);
    let pitch = TAU / count as f32;
    let width = (inner * pitch * plot.look.thickness).clamp(LEAST_WIDTH, MOST_WIDTH);
    let start = inner + GAP;
    let reach = (outer - start - width).max(0.0);
    let toward = |index: usize| {
        let angle = -FRAC_PI_2 + pitch * (index as f32 + 0.5);
        Point::new(angle.cos(), angle.sin())
    };
    let spoke = |index: usize, level: f32| {
        let direction = toward(index);
        let from = start + width / 2.0;
        (
            middle + direction * from,
            middle + direction * (from + reach * level),
        )
    };
    if plot.look.glow > 0.0 {
        for (index, level) in plot.values.iter().enumerate() {
            let tint = plot.inks.solid(plot.place(index), *level);
            halo(ctx, spoke(index, *level), width, plot.look.glow, tint);
        }
    }
    for (index, level) in plot.values.iter().enumerate() {
        let (from, to) = spoke(index, *level);
        ctx.draw_segment(from, to, width, plot.inks.solid(plot.place(index), *level));
    }
    if let Some(peaks) = plot.peaks {
        for (index, (level, peak)) in plot.values.iter().zip(peaks).enumerate() {
            if *peak <= level + SHOWN_ABOVE {
                continue;
            }
            let point = middle + toward(index) * (start + width + reach * peak);
            let color = plot.inks.solid(plot.place(index), *peak);
            ctx.draw_circle(point, width * PEAK_DOT, color.scale_alpha(plot.look.peaks));
        }
    }
    if let Some(center) = &plot.center {
        ctx.with_opacity(plot.look.hub, |ctx| {
            hub(ctx, plot, middle, inner - GAP, center);
        });
    }
}

fn hub(ctx: &mut PaintCtx<'_>, plot: &Plot<'_>, middle: Point, radius: f32, center: &Center<'_>) {
    match center.cover {
        Some(cover) => {
            let side = radius * 2.0 * (1.0 + PULSE * center.pulse.clamp(0.0, 1.0));
            let rect = Rect::new(middle.x - side / 2.0, middle.y - side / 2.0, side, side);
            ctx.draw_sprite(
                Sprite::new(rect, cover.clone())
                    .radius(side / 2.0)
                    .turned(center.turn),
            );
        }
        None => ctx.draw_ring(
            Ring::new(middle, radius * 2.0).stroke(RING, plot.inks.at(0.0).scale_alpha(RING_ALPHA)),
        ),
    }
}
