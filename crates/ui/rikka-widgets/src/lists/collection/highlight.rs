use std::hash::Hash;

use rikka_types::{Color, Point, Rect, Size};
use rikka_ui::motion::indicator::{self, Indicator};
use rikka_ui::{Axis, Corner, PaintCtx, Quad, motion};

use crate::blocks::drop_zone;

const HOVER: (&str, &str) = ("highlights", "hover");

const AIM: (&str, &str) = ("highlights", "aim");

const SELECTION: (&str, &str) = ("highlights", "selection");

const CROSS: &str = "cross";

#[derive(Debug, Default)]
struct Fill {
    indicator: Indicator,
    shape: Option<(f32, Size)>,
    across: Option<(usize, f32)>,
}

impl Fill {
    fn resolve(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        key: impl Hash + Copy,
        along: Axis,
        target: Option<(usize, Rect)>,
        color: Color,
    ) -> Option<(Rect, Color)> {
        if let Some((cell, rect)) = target {
            let cross = cross_coord(along, rect);
            match self.across {
                None => ctx.jump((key, CROSS), cross),
                Some((was, at)) if was == cell => ctx.shift((key, CROSS), cross - at),
                Some(_) => {}
            }
            self.across = Some((cell, cross));
            self.shape = Some((cross, rect.size));
        }
        let slot = target.map(|(cell, rect)| (cell, along.coord(rect.origin)));
        let resolved = self
            .indicator
            .resolve(ctx, key, slot, color, motion::INDICATOR);
        if resolved.is_none() {
            self.across = None;
        }
        let (position, tint) = resolved?;
        let (cross, size) = self.shape?;
        let cross = ctx.animate_curve((key, CROSS), cross, motion::INDICATOR);
        let origin = along.point(position, cross);
        Some((Rect::from_origin_size(origin, size), tint))
    }

    fn vanish(&mut self, ctx: &mut PaintCtx<'_>, key: impl Hash + Copy) {
        self.indicator.vanish(ctx, key);
        ctx.restart((key, CROSS));
        self.shape = None;
        self.across = None;
    }
}

fn cross_coord(along: Axis, rect: Rect) -> f32 {
    along.across().coord(rect.origin)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct HighlightRect {
    along: Axis,
    fill: Option<Rect>,
}

impl HighlightRect {
    pub fn emphasis(self, cell: Rect) -> f32 {
        match self.fill {
            Some(fill) => indicator::emphasis(
                self.along.coord(fill.origin),
                self.along.coord(cell.origin),
                self.along.length(fill.size),
            ),
            None => 0.0,
        }
    }
}

#[derive(Debug, Default)]
pub struct Highlights {
    hover: Fill,
    selection: Fill,
    aim: Fill,
}

impl Highlights {
    pub fn paint(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        along: Axis,
        cell_rect: impl Fn(usize) -> Rect,
        selected: Option<usize>,
        hovered: Option<usize>,
    ) -> HighlightRect {
        let radius = Corner::Item.radius();
        let selection_color = ctx.theme().palette().selection;
        let hovered = hovered
            .filter(|cell| selected != Some(*cell))
            .map(|cell| (cell, cell_rect(cell)));
        self.paint_hover(ctx, along, hovered);

        let origin = ctx.bounds().origin;
        let selection_target =
            selected.map(|cell| (cell, cell_rect(cell).translate(Point::ZERO - origin)));
        let Some((rect, tint)) =
            self.selection
                .resolve(ctx, SELECTION, along, selection_target, selection_color)
        else {
            return HighlightRect { along, fill: None };
        };
        let rect = rect.translate(origin);
        ctx.draw_quad(Quad::new(rect).fill(tint).radius(radius));
        HighlightRect {
            along,
            fill: Some(rect),
        }
    }

    fn paint_hover(&mut self, ctx: &mut PaintCtx<'_>, along: Axis, hovered: Option<(usize, Rect)>) {
        let color = ctx.theme().hover_layer();
        let origin = ctx.bounds().origin;
        let target = hovered.map(|(cell, rect)| (cell, rect.translate(Point::ZERO - origin)));
        if let Some((rect, tint)) = self.hover.resolve(ctx, HOVER, along, target, color) {
            let quad = Quad::new(rect.translate(origin)).fill(tint);
            ctx.draw_quad(quad.radius(Corner::Item.radius()));
        }
    }

    pub(crate) fn aiming(&self) -> bool {
        self.aim.across.is_some()
    }

    pub(crate) fn aim(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        along: Axis,
        aimed: Option<(usize, Rect)>,
    ) {
        let origin = ctx.bounds().origin;
        let aimed = aimed.map(|(cell, rect)| (cell, rect.translate(Point::ZERO - origin)));
        if let Some((rect, shown)) = self.aim.resolve(ctx, AIM, along, aimed, Color::WHITE) {
            let rect = rect.translate(origin);
            ctx.with_opacity(shown.a, |ctx| drop_zone::paint_glow(ctx, rect));
        }
    }

    pub(crate) fn paint_riding(
        &mut self,
        ctx: &mut PaintCtx<'_>,
        along: Axis,
        hovered: Option<(usize, Rect)>,
    ) {
        self.selection.vanish(ctx, SELECTION);
        match hovered {
            Some(_) => self.paint_hover(ctx, along, hovered),
            None => self.hover.vanish(ctx, HOVER),
        }
    }
}

pub(crate) fn paint_selection(ctx: &mut PaintCtx<'_>, rect: Rect, clip: Rect) {
    let fill = ctx.theme().palette().selection;
    let quad = Quad::new(rect).fill(fill).radius(Corner::Item.radius());
    ctx.clipped(clip, |ctx| ctx.draw_quad(quad));
}
