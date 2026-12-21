use std::any::Any;
use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use rikka_theme::Theme;
use rikka_types::{Point, Rect};
use rikka_ui::scroll::EdgeScroll;
use rikka_ui::{
    Accept, Corner, DragActions, DragIcon, DragStart, Event, EventCtx, Offer, PaintCtx, Styled,
    View, clear_drag_payload, hash_of, set_drag_payload,
};

use crate::blocks::container::container;
use crate::lists::collection::sweep::Edge;
use crate::lists::collection::{Cell, Collection, CollectionState, KeyFn, Lines, Memo, Slot};

const KIND: &str = "application/x-rikka-reorder";

static LIFTS: AtomicU64 = AtomicU64::new(1);

pub(crate) type LiftFn = Rc<dyn Fn(usize) -> Option<Lift>>;

type Carry = Rc<dyn Fn()>;

/// The rows one drag carries and the places they may land.
///
/// `rows` starts at the pressed row, which stands for the whole run while it
/// is carried; the rest of the run folds away until it lands. `stops` are the
/// row indexes the run may land before, `count` meaning the end of the list.
#[must_use]
#[derive(Clone)]
pub struct Lift {
    rows: Range<usize>,
    stops: Vec<usize>,
    offer: Offer,
    carry: Option<Carry>,
}

impl Lift {
    pub fn new(rows: Range<usize>, stops: impl IntoIterator<Item = usize>) -> Lift {
        let mut stops: Vec<usize> = stops.into_iter().collect();
        stops.sort_unstable();
        stops.dedup();
        Lift {
            rows,
            stops,
            offer: Offer::new(),
            carry: None,
        }
    }

    /// Offers more data with the drag, so targets outside the list can take it.
    pub fn offer(mut self, offer: Offer) -> Lift {
        self.offer = offer;
        self
    }

    /// Hands `cargo` to whoever takes the drag through `take_drag_payload`.
    /// A drop back into the list clears it.
    pub fn carrying<T: Any + Clone>(mut self, cargo: T) -> Lift {
        self.carry = Some(Rc::new(move || set_drag_payload(cargo.clone())));
        self
    }

    fn lands(&self, stop: usize) -> bool {
        (stop < self.rows.start || stop > self.rows.end) && self.stops.binary_search(&stop).is_ok()
    }
}

impl std::fmt::Debug for Lift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lift")
            .field("rows", &self.rows)
            .field("stops", &self.stops)
            .finish_non_exhaustive()
    }
}

/// A run of rows dropped at a new place: `rows` should move before the row
/// at `before`, or to the end of the list when `before` is the row count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reordered {
    pub rows: Range<usize>,
    pub before: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    Stay,
    Before(u64),
    End,
}

#[derive(Debug)]
struct Resolved {
    made: u64,
    head: usize,
    lift: Lift,
}

#[derive(Debug)]
struct Carried {
    head: u64,
    resolved: Option<Resolved>,
    mime: String,
    grip: f32,
    over: Option<Point>,
    landing: Landing,
    landed: Option<u64>,
    cargo: bool,
    edge: EdgeScroll,
}

#[derive(Debug)]
struct Order {
    key: u64,
    shown: Box<[usize]>,
    hole: usize,
}

impl Order {
    fn model(&self, index: usize) -> usize {
        self.shown[index]
    }

    fn display(&self, model: usize) -> Option<usize> {
        self.shown.iter().position(|shown| *shown == model)
    }
}

#[derive(Debug)]
struct Shown {
    made: u64,
    order: Rc<Order>,
    list: Rc<Collection>,
}

#[derive(Debug, Default)]
pub(crate) struct Reordering {
    carried: Option<Carried>,
    shown: Option<Shown>,
}

impl Reordering {
    pub(crate) fn previews(&self) -> bool {
        self.shown.is_some()
    }
}

impl Collection {
    pub(super) fn lift_at(&self, index: usize) -> Option<Lift> {
        if !matches!(self.lines, Lines::Down | Lines::Across) || self.props.named.is_none() {
            return None;
        }
        let lift = (self.props.lifts.as_ref()?)(index)?;
        (lift.rows.start == index && lift.rows.end > index && lift.rows.end <= self.count)
            .then_some(lift)
    }

    pub(super) fn lift_from(
        &self,
        state: &mut CollectionState,
        index: usize,
        from: Point,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let (Some(lift), Some(named)) = (self.lift_at(index), &self.props.named) else {
            return false;
        };
        let rect = self.surface(state, body).cell(index);
        let mime = format!(
            "{KIND};pid={};lift={}",
            std::process::id(),
            LIFTS.fetch_add(1, Ordering::Relaxed)
        );
        if let Some(carry) = &lift.carry {
            carry();
        }
        let offer = lift.offer.clone().with(mime.clone(), Vec::<u8>::new());
        let icon = self.ghost(index, rect, from, ctx.theme());
        ctx.release_pointer();
        ctx.start_drag(DragStart::new(offer, icon).actions(DragActions::MOVE));
        ctx.set_handled();
        let along = self.along();
        state.hovered = None;
        state.reordering.carried = Some(Carried {
            head: named(index),
            mime,
            grip: along.coord(from) - along.coord(rect.origin),
            over: None,
            landing: Landing::Stay,
            landed: None,
            cargo: lift.carry.is_some(),
            edge: EdgeScroll::default(),
            resolved: Some(Resolved {
                made: self.made,
                head: index,
                lift,
            }),
        });
        true
    }

    fn ghost(&self, index: usize, rect: Rect, grip: Point, theme: &Theme) -> DragIcon {
        let cell = Rc::clone(&self.cell);
        let slot = Slot {
            index,
            selected: self.selection() == Some(index),
        };
        let palette = theme.palette();
        let hotspot = Point::new(grip.x - rect.x(), grip.y - rect.y());
        DragIcon::new(rect.size, hotspot, theme.clone(), move || {
            container(cell(slot))
                .background(palette.surface)
                .border(1.0, palette.outline)
                .radius(Corner::Item)
                .fill()
                .build()
        })
    }

    pub(super) fn carried(
        &self,
        state: &mut CollectionState,
        event: &Event,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let Some(carried) = state.reordering.carried.as_ref() else {
            return false;
        };
        let landed = carried.landed.is_some();
        match event {
            Event::DragMoved { position, offer } if offer.offers(&carried.mime) => {
                ctx.accept_drag(Accept::moving(carried.mime.clone()));
                ctx.set_handled();
                if !landed {
                    self.hover(state, Some(*position), body, ctx);
                }
                true
            }
            Event::DragLeft => {
                if !landed {
                    self.hover(state, None, body, ctx);
                }
                true
            }
            Event::DragDropped {
                position, offer, ..
            } if offer.offers(&carried.mime) => {
                ctx.set_handled();
                self.drop_at(state, *position, body, ctx);
                true
            }
            Event::DragEnded(_) => {
                state.reordering = Reordering::default();
                ctx.handle().rebuild();
                false
            }
            _ => false,
        }
    }

    fn hover(
        &self,
        state: &mut CollectionState,
        at: Option<Point>,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) {
        let landing = match at {
            Some(at) => self.landing_at(state, at, body),
            None => Landing::Stay,
        };
        let Some(carried) = state.reordering.carried.as_mut() else {
            return;
        };
        let shown = carried.over.is_some() != at.is_some();
        carried.over = at;
        if at.is_none() {
            carried.edge.stop();
        }
        if shown || carried.landing != landing {
            carried.landing = landing;
            ctx.handle().rebuild();
        }
        ctx.request_paint();
    }

    fn drop_at(&self, state: &mut CollectionState, at: Point, body: Rect, ctx: &mut EventCtx<'_>) {
        let landing = self.landing_at(state, at, body);
        let reordered = self.reordered(state, landing);
        let Some(carried) = state.reordering.carried.as_mut() else {
            return;
        };
        if carried.cargo {
            clear_drag_payload();
        }
        carried.edge.stop();
        ctx.handle().rebuild();
        let Some(reordered) = reordered else {
            carried.over = None;
            carried.landing = Landing::Stay;
            return;
        };
        carried.over = Some(at);
        carried.landing = landing;
        carried.landed = Some(self.made);
        ctx.act(&self.props.on_reorder, (reordered,));
    }

    fn reordered(&self, state: &CollectionState, landing: Landing) -> Option<Reordered> {
        let carried = state.reordering.carried.as_ref()?;
        let (head, lift) = self.carried_lift(carried)?;
        let before = self.stop_of(landing, lift);
        (before != head).then(|| Reordered {
            rows: lift.rows.clone(),
            before,
        })
    }

    fn index_of(&self, name: u64) -> Option<usize> {
        let named = self.props.named.as_ref()?;
        (0..self.count).find(|index| named(*index) == name)
    }

    fn resolve(&self, head: u64) -> Option<Resolved> {
        let index = self.index_of(head)?;
        Some(Resolved {
            made: self.made,
            head: index,
            lift: self.lift_at(index)?,
        })
    }

    fn carried_lift<'a>(&self, carried: &'a Carried) -> Option<(usize, &'a Lift)> {
        carried
            .resolved
            .as_ref()
            .filter(|resolved| resolved.made == self.made)
            .map(|resolved| (resolved.head, &resolved.lift))
    }

    fn stop_of(&self, landing: Landing, lift: &Lift) -> usize {
        let stop = match landing {
            Landing::Stay => None,
            Landing::Before(name) => self.index_of(name),
            Landing::End => Some(self.count),
        };
        stop.filter(|stop| lift.lands(*stop))
            .unwrap_or(lift.rows.start)
    }

    fn landing_at(&self, state: &CollectionState, at: Point, body: Rect) -> Landing {
        let (Some(carried), Some(named)) = (&state.reordering.carried, &self.props.named) else {
            return Landing::Stay;
        };
        let Some((_, lift)) = self.carried_lift(carried) else {
            return Landing::Stay;
        };
        let order = self.current_order(state);
        let along = self.along();
        let top = along.coord(at) - along.coord(body.origin) + state.viewing.scroll.rendered()
            - carried.grip;
        let mut best = (f32::INFINITY, Landing::Stay);
        let mut consider = |landing: Landing, reach: f32| {
            let distance = (reach - top).abs();
            if distance < best.0 {
                best = (distance, landing);
            }
        };
        let mut reach = 0.0;
        for display in 0..state.spans.count() {
            let model = order.map_or(display, |order| order.model(display));
            if model >= self.count {
                break;
            }
            if lift.rows.contains(&model) {
                continue;
            }
            if model == lift.rows.end {
                consider(Landing::Stay, reach);
            }
            if lift.lands(model) {
                consider(Landing::Before(named(model)), reach);
            }
            reach += state.spans.height(display);
        }
        if lift.rows.end == self.count {
            consider(Landing::Stay, reach);
        }
        if lift.lands(self.count) {
            consider(Landing::End, reach);
        }
        best.1
    }

    fn current_order<'a>(&self, state: &'a CollectionState) -> Option<&'a Order> {
        state
            .reordering
            .shown
            .as_ref()
            .filter(|shown| shown.made == self.made)
            .map(|shown| &*shown.order)
    }

    pub(super) fn carry_edges(
        &self,
        state: &mut CollectionState,
        ctx: &mut PaintCtx<'_>,
        body: Rect,
    ) {
        let furthest = state.furthest(state.room);
        let CollectionState {
            reordering,
            viewing,
            ..
        } = state;
        let Some(carried) = reordering
            .carried
            .as_mut()
            .filter(|carried| carried.landed.is_none())
        else {
            return;
        };
        let Some(at) = carried.over else {
            return;
        };
        let edge = Edge {
            body,
            pointer: at,
            furthest,
        };
        if !edge.follow(self.along(), &mut carried.edge, viewing, ctx) {
            return;
        }
        let landing = self.landing_at(state, at, body);
        if let Some(carried) = state.reordering.carried.as_mut()
            && carried.landing != landing
        {
            carried.landing = landing;
            ctx.request_build();
        }
    }

    pub(super) fn reorder_view(&self, state: &mut CollectionState) -> Option<Rc<Collection>> {
        let reordering = &mut state.reordering;
        if reordering
            .carried
            .as_ref()
            .and_then(|carried| carried.landed)
            .is_some_and(|made| made != self.made)
        {
            *reordering = Reordering::default();
        }
        if let Some(carried) = reordering.carried.as_mut()
            && carried
                .resolved
                .as_ref()
                .is_none_or(|resolved| resolved.made != self.made)
        {
            carried.resolved = self.resolve(carried.head);
        }
        reordering.shown = reordering
            .carried
            .as_ref()
            .and_then(|carried| self.order_for(carried))
            .map(|order| {
                let order = Rc::new(order);
                Shown {
                    made: self.made,
                    list: Rc::new(self.ordered(Rc::clone(&order))),
                    order,
                }
            });
        self.shown(state)
    }

    pub(super) fn shown(&self, state: &CollectionState) -> Option<Rc<Collection>> {
        state
            .reordering
            .shown
            .as_ref()
            .filter(|shown| shown.made == self.made)
            .map(|shown| Rc::clone(&shown.list))
    }

    fn order_for(&self, carried: &Carried) -> Option<Order> {
        if carried.over.is_none() && carried.landed.is_none() {
            return None;
        }
        let (head, lift) = self.carried_lift(carried)?;
        let before = self.stop_of(carried.landing, lift);
        let mut shown = Vec::with_capacity(self.count + 1 - lift.rows.len());
        let mut hole = 0;
        for model in 0..self.count {
            if model == before {
                hole = shown.len();
                shown.push(head);
            }
            if !lift.rows.contains(&model) {
                shown.push(model);
            }
        }
        if before == self.count {
            hole = shown.len();
            shown.push(head);
        }
        Some(Order {
            key: hash_of((self.made, head, before, self.count)),
            shown: shown.into(),
            hole,
        })
    }

    fn ordered(&self, order: Rc<Order>) -> Collection {
        let mut props = self.props.clone();
        props.named = self.props.named.clone().map(|named| {
            let order = Rc::clone(&order);
            Rc::new(move |index: usize| named(order.model(index))) as KeyFn
        });
        props.memo = self.props.memo.clone().map(|memo| {
            let order = Rc::clone(&order);
            Rc::new(move |index: usize| match index == order.hole {
                true => None,
                false => memo(order.model(index)),
            }) as Memo
        });
        let reachable = self.props.reachable.clone();
        let reaching = Rc::clone(&order);
        props.reachable = Some(Rc::new(move |index: usize| {
            index != reaching.hole
                && reachable
                    .as_ref()
                    .is_none_or(|reaches| reaches(reaching.model(index)))
        }));
        let displayed = |model: Option<usize>| {
            model
                .and_then(|model| order.display(model))
                .filter(|display| *display != order.hole)
        };
        props.selected = displayed(self.props.selected);
        props.focus = displayed(self.props.focus);
        props.reveal = None;
        props.lifts = None;
        props.drags = None;
        props.on_pointer = None;
        props.typeahead = None;
        props.on_visible = Default::default();
        props.on_approach_start = Default::default();
        props.on_approach_end = Default::default();
        let cell = Rc::clone(&self.cell);
        let placing = Rc::clone(&order);
        let cell: Cell = Rc::new(move |slot: Slot| {
            let built = cell(Slot {
                index: placing.model(slot.index),
                selected: slot.selected,
            });
            match slot.index == placing.hole {
                true => built.opacity(0.0),
                false => built,
            }
        });
        Collection {
            lines: self.lines,
            count: order.shown.len(),
            cell,
            made: hash_of((self.made, order.key)),
            props,
            style: self.style,
        }
    }
}
