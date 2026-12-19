use desk_layout::{Area, EDGES, Layout, Place, Projection, Widget, WidgetId, handle};
use rikka_theme::{Corner, Theme};
use rikka_types::{Color, Point, Rect, ResizeEdge, Size};
use rikka_ui::{IconGlyph, PaintCtx, Quad, motion};
use shell_desk::widgets;

use super::toolbar;
use crate::session::{DragPreview, Hovered};

const RING: f32 = 2.0;
const HOVER_RING: f32 = 1.5;
const RING_GAP: f32 = 3.0;
const HOVER_ALPHA: f32 = 0.7;
const GHOST_ALPHA: f32 = 0.82;
const GHOST_SYMBOL: f32 = 32.0;
const GHOST_SHARE: f32 = 0.4;
const SEAT: &str = "ring";
const HANDLE_LENGTH: f32 = 18.0;
const HANDLE_THICKNESS: f32 = 5.0;
const HANDLE_CORNER: f32 = 9.0;
const HANDLE_BORDER: f32 = 1.5;
const HANDLE_GROWTH: f32 = 1.35;

pub(super) struct Shown<'a> {
    pub(super) layout: &'a Layout,
    pub(super) area: &'a Area,
    pub(super) projection: Projection,
    pub(super) grabbed: Option<WidgetId>,
    pub(super) theme: &'a Theme,
}

pub(super) struct Selection<'a> {
    pub(super) widget: &'a Widget,
    pub(super) rect: Rect,
    pub(super) others: Vec<Rect>,
}

impl Shown<'_> {
    pub(super) fn hovered(&self, hovered: Hovered) -> Option<WidgetId> {
        match hovered {
            Hovered::Widget(id) if self.layout.get(id).is_some() => Some(id),
            _ => None,
        }
    }

    pub(super) fn hover_rect(&self, id: WidgetId) -> Option<Rect> {
        let desk = self.layout.rect_of(id, self.area)?;
        Some(self.projection.rect(desk))
    }

    pub(super) fn hover_ring(&self, rect: Rect, ctx: &mut PaintCtx<'_>) {
        let color = self.theme.palette().text_muted.with_alpha(HOVER_ALPHA);
        ring(rect, self.projection.scale(), HOVER_RING, color, ctx);
    }

    pub(super) fn ring(&self, rect: Rect, ctx: &mut PaintCtx<'_>) {
        let accent = self.theme.palette().accent;
        ring(rect, self.projection.scale(), RING, accent, ctx);
    }

    pub(super) fn selection(
        &self,
        id: WidgetId,
        fresh: bool,
        ctx: &mut PaintCtx<'_>,
    ) -> Option<Selection<'_>> {
        let widget = self.layout.get(id)?;
        let desk = widget.rect(self.area);
        if fresh || self.grabbed == Some(id) {
            ctx.jump(SEAT, desk);
        }
        let desk = ctx.animate_curve(SEAT, desk, motion::GLIDE);
        let others = self
            .layout
            .rects_except(id, self.area)
            .into_iter()
            .map(|desk| self.projection.rect(desk))
            .collect();
        Some(Selection {
            widget,
            rect: self.projection.rect(desk),
            others,
        })
    }

    pub(super) fn bar(&self, widget: &Widget, hovered: Option<Hovered>) -> toolbar::Bar {
        let hovered = match hovered {
            Some(Hovered::Tool(tool)) => Some(tool),
            _ => None,
        };
        let chips = match widget.place {
            Place::Grid { size, .. } => toolbar::Chips::Sizes {
                sizes: widget.kind().sizes(),
                size,
            },
            Place::Free(frame) => toolbar::Chips::Span {
                spanning: frame.width >= 1.0,
            },
        };
        toolbar::Bar {
            widget: widget.id,
            chips,
            hovered,
        }
    }

    pub(super) fn handles(
        &self,
        widget: &Widget,
        rect: Rect,
        hovered: Option<Hovered>,
        ctx: &mut PaintCtx<'_>,
    ) {
        if !widget.place.is_free() {
            return;
        }
        let palette = self.theme.palette();
        let lit = match hovered {
            Some(Hovered::Edge(edge)) => Some(edge),
            _ => None,
        };
        for edge in EDGES {
            let growth = ctx.animate_curve(
                ("handle", edge),
                if lit == Some(edge) {
                    HANDLE_GROWTH
                } else {
                    1.0
                },
                motion::MORPH,
            );
            let center = handle(edge, rect.inflate(RING_GAP));
            let (width, height) = match edge {
                ResizeEdge::Left | ResizeEdge::Right => (HANDLE_THICKNESS, HANDLE_LENGTH),
                ResizeEdge::Top | ResizeEdge::Bottom => (HANDLE_LENGTH, HANDLE_THICKNESS),
                _ => (HANDLE_CORNER, HANDLE_CORNER),
            };
            let shape = Rect::from_center(center, Size::new(width * growth, height * growth));
            ctx.draw_quad(
                Quad::new(shape)
                    .radius(shape.width().min(shape.height()) / 2.0)
                    .fill(palette.surface)
                    .stroke(HANDLE_BORDER, palette.accent),
            );
        }
    }
}

fn ring(rect: Rect, scale: f32, width: f32, color: Color, ctx: &mut PaintCtx<'_>) {
    let radius = Corner::Window.radius() * scale + RING_GAP;
    ctx.draw_quad(
        Quad::new(rect.inflate(RING_GAP))
            .radius(radius)
            .stroke(width, color),
    );
}

pub(super) fn drag_preview(
    drag_preview: DragPreview,
    projection: Projection,
    theme: &Theme,
    ctx: &mut PaintCtx<'_>,
) {
    let palette = theme.palette();
    let scale = projection.scale();
    let extent = drag_preview.extent;
    let size = Size::new(extent.width * scale, extent.height * scale);
    let rect = Rect::from_origin_size(
        Point::new(
            drag_preview.at.x - drag_preview.grab.x * size.width,
            drag_preview.at.y - drag_preview.grab.y * size.height,
        ),
        size,
    );
    let radius = Corner::Window.radius() * scale;
    ctx.draw_quad(
        Quad::new(rect)
            .radius(radius)
            .fill(palette.surface.with_alpha(GHOST_ALPHA))
            .stroke(RING, palette.accent),
    );
    let symbol = (size.height * GHOST_SHARE).min(GHOST_SYMBOL);
    ctx.draw_icon(
        Rect::from_center(rect.center(), Size::new(symbol, symbol)),
        IconGlyph::from(widgets::about(drag_preview.kind).symbol).spec(symbol),
        palette.text,
    );
}
