use rikka_types::{Modifiers, Point, Rect};
use rikka_ui::scroll::{EdgeAxes, EdgeScroll, Viewing};
use rikka_ui::{Axis, Event, EventCtx, PaintCtx, motion};

use crate::controls::marquee::{Marquee, paint_marquee};
use crate::lists::collection::{Collection, CollectionState};

const SHOWN: &str = "marquee";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarqueeChange {
    Began(Modifiers),
    Covered(Vec<usize>),
}

#[derive(Debug, Default)]
pub(crate) struct Sweeping {
    sweep: Option<Sweep>,
    drawn: Option<Marquee>,
}

#[derive(Debug)]
struct Sweep {
    anchor: Point,
    pointer: Point,
    measured_at: f32,
    covered: Vec<usize>,
    edge: EdgeScroll,
}

impl Sweeping {
    pub(crate) fn is_active(&self) -> bool {
        self.sweep.is_some()
    }
}

pub(super) struct Edge {
    pub(super) body: Rect,
    pub(super) pointer: Point,
    pub(super) furthest: f32,
}

impl Edge {
    pub(super) fn follow(
        &self,
        along: Axis,
        scroll: &mut EdgeScroll,
        viewing: &mut Viewing,
        ctx: &mut PaintCtx<'_>,
    ) -> bool {
        let axes = match along {
            Axis::Vertical => EdgeAxes::Vertical,
            Axis::Horizontal => EdgeAxes::Horizontal,
        };
        let Some(travel) = scroll.step(self.body, self.pointer, axes, ctx.now()) else {
            return false;
        };
        let delta = along.coord(travel);
        if delta != 0.0 && !viewing.nudged(delta, self.furthest) {
            scroll.stop();
            return false;
        }
        ctx.request_frame();
        true
    }
}

impl Collection {
    pub(super) fn sweeps(&self) -> bool {
        self.props.on_marquee.handler().is_some()
    }

    pub(super) fn begin_sweep(
        &self,
        state: &mut CollectionState,
        position: Point,
        modifiers: Modifiers,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) {
        let surface = self.surface(state, body);
        let sweep = Sweep {
            anchor: surface.in_content(position),
            pointer: position,
            measured_at: surface.offset,
            covered: Vec::new(),
            edge: EdgeScroll::default(),
        };
        state.sweeping.sweep = Some(sweep);
        state.hovered = None;
        ctx.capture_pointer();
        if self.props.focusable {
            ctx.request_focus();
        }
        ctx.act(&self.props.on_marquee, (MarqueeChange::Began(modifiers),));
        ctx.request_paint();
    }

    pub(super) fn swept(
        &self,
        state: &mut CollectionState,
        event: &Event,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        if !state.sweeping.is_active() {
            return false;
        }
        match *event {
            Event::PointerMoved(position) => self.sweep_to(state, position, body, ctx),
            Event::PointerReleased { .. } | Event::PointerCancelled => {
                state.sweeping.sweep = None;
                ctx.release_pointer();
                ctx.request_paint();
            }
            _ => return false,
        }
        ctx.set_handled();
        true
    }

    fn sweep_to(
        &self,
        state: &mut CollectionState,
        position: Point,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) {
        let surface = self.surface(state, body);
        let Some(sweep) = state.sweeping.sweep.as_ref() else {
            return;
        };
        let reach = Marquee {
            from: surface.in_view(sweep.anchor),
            to: body.nearest(position),
        };
        let covered: Vec<usize> = surface
            .covered(reach.rect())
            .filter(|index| self.reaches(*index))
            .collect();
        let measured_at = surface.offset;
        let Some(sweep) = state.sweeping.sweep.as_mut() else {
            return;
        };
        if sweep.pointer != position {
            sweep.pointer = position;
            ctx.request_paint();
        }
        sweep.measured_at = measured_at;
        if covered != sweep.covered {
            sweep.covered.clone_from(&covered);
            ctx.act(&self.props.on_marquee, (MarqueeChange::Covered(covered),));
        }
    }

    pub(super) fn follow_edges(
        &self,
        state: &mut CollectionState,
        ctx: &mut PaintCtx<'_>,
        body: Rect,
        furthest: f32,
    ) {
        let CollectionState {
            sweeping, viewing, ..
        } = state;
        let Some(sweep) = sweeping.sweep.as_mut() else {
            return;
        };
        let edge = Edge {
            body,
            pointer: sweep.pointer,
            furthest,
        };
        edge.follow(self.along(), &mut sweep.edge, viewing, ctx);
    }

    pub(super) fn paint_sweep(
        &self,
        state: &mut CollectionState,
        ctx: &mut PaintCtx<'_>,
        body: Rect,
    ) {
        if !self.sweeps() {
            return;
        }
        let surface = self.surface(state, body);
        let current = state.sweeping.sweep.as_ref().map(|sweep| {
            let marquee = Marquee {
                from: sweep.anchor,
                to: surface.in_content(body.nearest(sweep.pointer)),
            };
            (marquee, sweep.measured_at != surface.offset)
        });
        let drawn = current.map(|(marquee, _)| marquee).or(state.sweeping.drawn);
        let shown_rect = drawn.map(|marquee| {
            Marquee {
                from: surface.in_view(marquee.from),
                to: surface.in_view(marquee.to),
            }
            .rect()
        });
        if current.is_some_and(|(_, scrolled)| scrolled) {
            ctx.request_pointer_replay();
        }
        let shown = ctx.presence(SHOWN, current.is_some(), motion::HOVER, motion::HOVER);
        state.sweeping.drawn = drawn.filter(|_| current.is_some() || shown > 0.0);
        let (Some(rect), Some(area)) = (shown_rect, ctx.visible().intersection(&body)) else {
            return;
        };
        if shown <= 0.0 {
            return;
        }
        ctx.topmost(|ctx| {
            ctx.clipped(area, |ctx| {
                ctx.with_opacity(shown, |ctx| paint_marquee(ctx, rect));
            });
        });
    }
}
