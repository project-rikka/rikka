use rikka_renderer::Joined;
use rikka_theme::Corner;
use rikka_types::{CornerRadii, Point, Rect, RoundedRect};
use rikka_ui::{Align, Anchor, Element, Layout, Length, PaintCtx, Quad, View, Widget, motion};
use shell_kit::taskbar::{DEPTH, Edge};

use crate::axis;
use crate::dock::Dock;
use crate::island::cover_transition::{CoverTransition, CoverTransitionState};

pub(super) const FACE: &str = "island.face";

const ROUNDING: f32 = Corner::Window.radius();

const HAIRLINE: f32 = 0.5;

const OPEN: &str = "island.swell.open";

const REST: &str = "island.swell.rest";

const SHAPE: &str = "island.swell.shape";

const STAGE: &str = "island.stage";

const FOOTPRINT: usize = 0;

pub(crate) struct Swell {
    dock: Dock,
    card: Option<Element>,
    open: bool,
    cover_transition: CoverTransition,
}

#[derive(Debug, Default)]
pub(crate) struct SwellState {
    flown: CoverTransitionState,
    opened: f32,
}

pub(crate) fn swell(dock: Dock, card: Option<Element>, cover_transition: CoverTransition) -> Swell {
    Swell {
        dock,
        open: card.is_some(),
        card,
        cover_transition,
    }
}

impl Swell {
    fn edge(&self) -> Edge {
        self.dock.edge()
    }
}

impl Widget for Swell {
    type State = SwellState;

    fn layout(&self) -> Layout {
        stage(self.edge())
    }

    fn paint(&self, state: &mut SwellState, ctx: &mut PaintCtx<'_>) {
        let edge = self.edge();
        let origin = ctx.bounds().origin;
        let frame = Rect::from_origin_size(Point::ZERO, ctx.bounds().size);
        let Some(face) = ctx
            .child_rect(FOOTPRINT)
            .map(|rect| rect.translate(-origin))
        else {
            return;
        };
        let carried = newest(ctx).map(|rect| rect.translate(-origin));
        let card = carried.filter(|_| self.open);
        let curve = match card {
            Some(_) => motion::SWELL,
            None => motion::RESHAPE,
        };
        self.cover_transition
            .paint(&mut state.flown, ctx, face, card, curve);

        let open = ctx.progress(OPEN, card.is_some(), motion::SWELL, motion::RESHAPE);
        let shut = std::mem::replace(&mut state.opened, open) <= 0.0;
        let Some(carried) = carried else {
            return;
        };
        let near = edge.local(frame, face);
        let tucked = Rect::new(near.x(), DEPTH, near.width(), 0.0);
        let carried = edge.local(frame, carried);
        let full = Rect::new(carried.x(), DEPTH, carried.width(), carried.max_y() - DEPTH);
        if shut {
            ctx.jump(REST, tucked);
            ctx.jump(SHAPE, full);
        }
        let rest = ctx.animate_curve(REST, tucked, motion::RESHAPE);
        let shape = ctx.animate_curve(SHAPE, full, motion::RESHAPE);
        let swell = between(rest, shape, open);
        let rounding = ROUNDING.min(swell.height() / 2.0).min(swell.width() / 2.0);
        let radii = edge.radii(CornerRadii::new(0.0, 0.0, rounding, rounding));
        if swell.height() >= HAIRLINE {
            let fill = ctx.palette().background;
            let limb = RoundedRect::new(edge.place(frame, swell).translate(origin), radii);
            ctx.draw_quad(Quad::new(limb.rect).fill(fill).radius(radii));
            ctx.glass_with_shadow(limb);
            let strip = edge
                .place(frame, Rect::new(0.0, 0.0, edge.length(frame), DEPTH))
                .translate(origin);
            let joined = Joined::new(RoundedRect::rect(strip), limb);
            for (square, hollow) in joined.iter().flat_map(Joined::fillets).flatten() {
                ctx.draw_quad(Quad::new(square).fill(fill).cut_out(hollow));
            }
        }

        let body = Rect::new(swell.x(), 0.0, swell.width(), DEPTH + swell.height());
        ctx.set_children_clip(RoundedRect::new(
            edge.place(frame, body).translate(origin),
            radii,
        ));
        let pivot = edge
            .place(frame, Rect::new(swell.center().x, 0.0, 0.0, 0.0))
            .translate(origin)
            .origin;
        ctx.set_subtree_scale(swell.width() / shape.width(), pivot);
        ctx.set_subtree_opacity(motion::carried_opacity(open));
    }

    fn hit_test(&self, _bounds: Rect, _point: Point) -> bool {
        false
    }

    fn debug_name(&self) -> &'static str {
        "IslandSwell"
    }
}

pub(super) fn stage(edge: Edge) -> Layout {
    axis::layout(edge.axis().across())
        .align_items(Align::Center)
        .justify(edge.justify())
        .size(Length::FILL, Length::FILL)
        .placed_at(Point::ZERO)
}

fn newest(ctx: &PaintCtx<'_>) -> Option<Rect> {
    (FOOTPRINT + 1..)
        .map_while(|index| ctx.child_rect(index))
        .last()
}

fn between(from: Rect, to: Rect, progress: f32) -> Rect {
    let mix = |from: f32, to: f32| from * (1.0 - progress) + to * progress;
    Rect::new(
        mix(from.x(), to.x()),
        DEPTH,
        mix(from.width(), to.width()).max(0.0),
        mix(from.height(), to.height()).max(0.0),
    )
}

impl std::fmt::Debug for Swell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Swell")
            .field("open", &self.open)
            .finish_non_exhaustive()
    }
}

impl View for Swell {
    fn build(mut self) -> Element {
        let footprint = Element::new(Footprint).anchored(Anchor::covering(FACE));
        let card = self
            .card
            .take()
            .map(|card| card.transition(motion::carried()).keyed(STAGE));
        let children = std::iter::once(footprint).chain(card).collect();
        Element::with_children(self, children)
    }
}

struct Footprint;

impl Widget for Footprint {
    type State = ();

    fn hit_test(&self, _bounds: Rect, _point: Point) -> bool {
        false
    }

    fn debug_name(&self) -> &'static str {
        "IslandFootprint"
    }
}
