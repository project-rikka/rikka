mod ahead;
mod cells;
pub(crate) mod highlight;
pub(crate) mod lines;
mod reorder;
mod ride;
mod rider;
mod shuffle;
mod spans;
mod sweep;
mod walk;

use rikka_theme::Theme;
use rikka_ui::{
    Action, Arranged, Axis, Behavior, DRAG_SLOP, DragStart, Element, Env, Event, EventCtx, Inset,
    Layout, Length, PaintCtx, Reveal, ScrollAnchor, StateLayer, Style, Version, View, Widget,
    hash_of,
};
use rustc_hash::FxHashSet;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use rikka_types::{Key, Modifiers, Point, PointerButton, Rect, Size};

use crate::blocks::animated_position::AnimatedPosition;
use crate::lists::typeahead::{Typeahead, Typed};
use ahead::{Ahead, Heading};
use cells::{Cells, Keys};
use reorder::{LiftFn, Reordering};
use ride::{DriftState, Ride, Riders};
use rider::Rider;
use rikka_ui::scroll::{Following, Place, ScrollPosition, Viewing, bar};
use shuffle::{Change, Shuffle, Stage};
use std::sync::atomic::{AtomicU64, Ordering};
use sweep::Sweeping;

pub use highlight::Highlights;
pub(crate) use lines::Lines;
pub(crate) use spans::Spans;

pub(crate) use walk::KeyboardWalk;

pub use lines::Surface;
pub use reorder::{DroppedOnto, Lift, Reordered};
pub use sweep::MarqueeChange;

const ESTIMATE: f32 = 160.0;

const OPENING: f32 = 3.0;

const RETRIES: u8 = 3;

const SPARE: usize = 2;

const REACH: usize = 3;

const NUDGE: f32 = 0.5;

fn retains(standing: &FxHashSet<u64>, emitted: &mut FxHashSet<u64>, key: u64) -> bool {
    standing.contains(&key) && emitted.insert(key)
}

fn reached(here: Range<usize>, there: Range<usize>) -> Range<usize> {
    let start = here.start.min(there.start);
    let end = here.end.max(there.end);
    match end - start <= there.len().saturating_mul(REACH) {
        true => start..end,
        false => there,
    }
}

type Cell = Rc<dyn Fn(Slot) -> Element>;
type KeyFn = Rc<dyn Fn(usize) -> u64>;
type Memo = Rc<dyn Fn(usize) -> Option<Version>>;
type Reaches = Rc<dyn Fn(usize) -> bool>;
type PointerFn = Rc<dyn Fn(&Event, &mut EventCtx<'_>, &Surface<'_>) -> bool>;
type DragFn = Rc<dyn Fn(usize, &Theme) -> Option<DragStart>>;
type TypedFn = Rc<dyn Fn(usize, &Typed<'_>) -> bool>;

#[derive(Clone, Copy, Debug)]
pub struct Slot {
    pub index: usize,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gravity {
    #[default]
    Start,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rearrange {
    #[default]
    Ride,
    Glide,
    Settle,
}

pub(crate) struct Props {
    pub(crate) uniform: Option<f32>,
    pub(crate) estimate: Option<f32>,
    pub(crate) gap: f32,
    pub(crate) padding: Inset,
    pub(crate) selected: Option<usize>,
    pub(crate) focus: Option<usize>,
    pub(crate) reveal: Option<usize>,
    pub(crate) follow: bool,
    pub(crate) subject: u64,
    pub(crate) place: Option<Place>,
    pub(crate) named: Option<KeyFn>,
    pub(crate) memo: Option<Memo>,
    pub(crate) reachable: Option<Reaches>,
    pub(crate) on_select: Action<(usize,)>,
    pub(crate) on_activate: Action<(usize,)>,
    pub(crate) on_focus: Action<(usize, Modifiers)>,
    pub(crate) on_key: Action<(Key, Modifiers, Option<usize>), bool>,
    pub(crate) press: Action<(PointerButton, Modifiers)>,
    pub(crate) on_marquee: Action<(MarqueeChange,)>,
    pub(crate) on_pointer: Option<PointerFn>,
    pub(crate) drags: Option<DragFn>,
    pub(crate) lifts: Option<LiftFn>,
    pub(crate) on_reorder: Action<(Reordered,)>,
    pub(crate) on_drop_onto: Action<(DroppedOnto,)>,
    pub(crate) aimed: Option<usize>,
    pub(crate) hole: Option<usize>,
    pub(crate) typeahead: Option<TypedFn>,
    pub(crate) on_visible: Action<(Range<usize>,)>,
    pub(crate) on_approach_start: Action,
    pub(crate) on_approach_end: Action,
    pub(crate) gravity: Gravity,
    pub(crate) activates_on_press: bool,
    pub(crate) focusable: bool,
    pub(crate) autofocus: bool,
    pub(crate) takes_tab: bool,
    pub(crate) lit: bool,
    pub(crate) rearrange: Rearrange,
    pub(crate) ordering: Option<u64>,
}

impl Default for Props {
    fn default() -> Self {
        Self {
            uniform: None,
            estimate: None,
            gap: 0.0,
            padding: Inset::NONE,
            selected: None,
            focus: None,
            reveal: None,
            follow: false,
            subject: 0,
            place: None,
            named: None,
            memo: None,
            reachable: None,
            on_select: Action::default(),
            on_activate: Action::default(),
            on_focus: Action::default(),
            on_key: Action::default(),
            press: Action::default(),
            on_marquee: Action::default(),
            on_pointer: None,
            drags: None,
            lifts: None,
            on_reorder: Action::default(),
            on_drop_onto: Action::default(),
            aimed: None,
            hole: None,
            typeahead: None,
            on_visible: Action::default(),
            on_approach_start: Action::default(),
            on_approach_end: Action::default(),
            gravity: Gravity::Start,
            activates_on_press: false,
            focusable: false,
            autofocus: false,
            takes_tab: false,
            lit: false,
            rearrange: Rearrange::Ride,
            ordering: None,
        }
    }
}

impl Clone for Props {
    fn clone(&self) -> Self {
        Self {
            place: self.place.clone(),
            named: self.named.clone(),
            memo: self.memo.clone(),
            reachable: self.reachable.clone(),
            on_select: self.on_select.clone(),
            on_activate: self.on_activate.clone(),
            on_focus: self.on_focus.clone(),
            on_key: self.on_key.clone(),
            press: self.press.clone(),
            on_marquee: self.on_marquee.clone(),
            on_pointer: self.on_pointer.clone(),
            drags: self.drags.clone(),
            lifts: self.lifts.clone(),
            on_reorder: self.on_reorder.clone(),
            on_drop_onto: self.on_drop_onto.clone(),
            typeahead: self.typeahead.clone(),
            on_visible: self.on_visible.clone(),
            on_approach_start: self.on_approach_start.clone(),
            on_approach_end: self.on_approach_end.clone(),
            ..*self
        }
    }
}
#[must_use]
#[derive(Widget)]
pub struct Collection {
    #[debug]
    lines: Lines,
    #[debug]
    count: usize,
    cell: Cell,
    made: u64,
    props: Props,
    #[style]
    style: Style,
}

pub fn lazy_column<V: View>(count: usize, cell: impl Fn(Slot) -> V + 'static) -> Collection {
    Collection::new(Lines::Down, count, cell)
}

pub fn lazy_row<V: View>(count: usize, cell: impl Fn(Slot) -> V + 'static) -> Collection {
    Collection::new(Lines::Across, count, cell)
}

pub fn lazy_grid<V: View>(
    columns: usize,
    count: usize,
    cell: impl Fn(Slot) -> V + 'static,
) -> Collection {
    Collection::new(Lines::Grid(columns.max(1)), count, cell)
}

pub fn lazy_tiles<V: View>(
    width: Length,
    count: usize,
    cell: impl Fn(Slot) -> V + 'static,
) -> Collection {
    let lines = match width.fixed() {
        Some(tile) => Lines::Tiles(tile.max(1.0)),
        None => Lines::Down,
    };
    Collection::new(lines, count, cell)
}

impl Collection {
    fn new<V: View>(lines: Lines, count: usize, cell: impl Fn(Slot) -> V + 'static) -> Self {
        Self::from_parts(
            lines,
            count,
            Rc::new(move |slot| cell(slot).build()),
            Props::default(),
            Style::default(),
        )
    }

    pub(crate) fn from_parts(
        lines: Lines,
        count: usize,
        cell: Cell,
        props: Props,
        style: Style,
    ) -> Self {
        static MADE: AtomicU64 = AtomicU64::new(1);
        Self {
            lines,
            count,
            cell,
            made: MADE.fetch_add(1, Ordering::Relaxed),
            props,
            style,
        }
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn columns(mut self, columns: usize) -> Self {
        self.lines = Lines::Grid(columns.max(1));
        self
    }

    pub fn tiles(mut self, width: impl Into<Length>) -> Self {
        self.lines = match width.into().fixed() {
            Some(tile) => Lines::Tiles(tile.max(1.0)),
            None => Lines::Down,
        };
        self
    }

    collection_methods!();

    fn guess(&self) -> f32 {
        self.props.estimate.unwrap_or(ESTIMATE).max(1.0)
    }

    fn pitch(&self) -> Option<f32> {
        self.props.uniform.map(|extent| extent + self.props.gap)
    }

    fn listed(&self, index: Option<usize>) -> Option<usize> {
        index.filter(|index| *index < self.count)
    }

    fn selection(&self) -> Option<usize> {
        self.listed(self.props.selected)
            .filter(|index| self.reaches(*index))
    }

    fn selected_index(&self) -> Option<usize> {
        self.listed(self.props.focus).or(self.selection())
    }

    fn reaches(&self, index: usize) -> bool {
        match &self.props.reachable {
            Some(reaches) => reaches(index),
            None => true,
        }
    }

    fn seat_at(&self, index: usize) -> Seat {
        Seat {
            index,
            name: self.props.named.as_ref().map(|named| named(index)),
        }
    }

    fn seat(&self) -> Option<Seat> {
        let wanted = self.listed(self.props.reveal).or(self.selected_index());
        wanted.map(|index| self.seat_at(index))
    }

    fn along(&self) -> Axis {
        self.lines.along()
    }

    fn corner(&self) -> Point {
        Point::new(self.props.padding.left(), self.props.padding.top())
    }

    fn body(&self, room: Rect) -> Rect {
        Rect::new(
            room.x() + self.props.padding.left(),
            room.y() + self.props.padding.top(),
            (room.width() - self.props.padding.horizontal()).max(0.0),
            (room.height() - self.props.padding.vertical()).max(0.0),
        )
    }

    fn across(&self, state: &CollectionState) -> usize {
        self.lines.across(state.breadth, self.props.gap)
    }

    fn bands(&self, across: usize) -> usize {
        self.count.div_ceil(across.max(1))
    }

    fn cells(&self) -> Cells {
        Cells {
            cell: Rc::clone(&self.cell),
            memo: self.props.memo.clone(),
            subject: self.props.subject,
            chosen: self.selection(),
            made: self.made,
        }
    }

    fn lifted(
        &self,
        state: &mut CollectionState,
        event: &Event,
        body: Rect,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        if self.props.drags.is_none() && self.props.lifts.is_none() {
            return false;
        }
        match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                modifiers,
            } => {
                let surface = self.surface(state, body);
                state.lifting = surface
                    .at(position)
                    .filter(|index| self.reaches(*index))
                    .map(|index| Lifting {
                        index,
                        from: position,
                        rect: surface.drawn_cell(index),
                        modifiers,
                        deferred: self.lift_at(index).is_some(),
                    });
                false
            }
            Event::PointerMoved(to) => {
                let Some(lifting) = state.lifting else {
                    return false;
                };
                if to.distance(lifting.from) <= DRAG_SLOP {
                    return false;
                }
                state.lifting = None;
                if self.lift_from(state, lifting, ctx) {
                    return true;
                }
                let Some(drag) = self
                    .props
                    .drags
                    .as_ref()
                    .and_then(|drags| drags(lifting.index, ctx.theme()))
                else {
                    return false;
                };
                ctx.release_pointer();
                ctx.start_drag(drag);
                ctx.set_handled();
                true
            }
            Event::PointerReleased { .. } => {
                if let Some(lifting) = state.lifting.take().filter(|lifting| lifting.deferred) {
                    self.choose(lifting.index, lifting.modifiers, ctx);
                }
                false
            }
            Event::PointerCancelled => {
                state.lifting = None;
                false
            }
            _ => false,
        }
    }

    fn hovered_at(&self, state: &CollectionState, body: Rect, at: Point) -> Option<Hovered> {
        self.surface(state, body)
            .at(at)
            .filter(|index| self.reaches(*index))
            .map(|index| Hovered { index, at })
    }

    fn surface<'a>(&self, state: &'a CollectionState, body: Rect) -> Surface<'a> {
        let across = self.across(state).max(1);
        Surface {
            ride: state.ride.as_ref(),
            ..self.surface_at(&state.spans, across, body, state.viewing.scroll.rendered())
        }
    }

    fn surface_at<'a>(
        &self,
        spans: &'a Spans,
        across: usize,
        body: Rect,
        offset: f32,
    ) -> Surface<'a> {
        Surface {
            body,
            lines: self.lines,
            offset,
            across,
            breadth: self
                .lines
                .breadth(self.along().across().room(body), across, self.props.gap),
            gap: self.props.gap,
            count: self.count,
            spans,
            ride: None,
        }
    }

    fn walked(&self, state: &CollectionState, room: f32) -> KeyboardWalk {
        KeyboardWalk {
            count: self.count,
            columns: match self.lines {
                Lines::Across => self.count.max(1),
                _ => self.across(state),
            },
            page: state.spans.page(room),
        }
    }

    fn aim_at_band(&self, state: &mut CollectionState, band: usize, room: f32) {
        let furthest = state.furthest(room);
        let (start, extent) = (state.spans.top(band), state.spans.height(band));
        state.viewing.aim_at(start, extent, room, furthest);
    }

    fn visibility(&self, state: &CollectionState) -> (u64, Range<usize>) {
        let across = self.across(state);
        let bands = state
            .spans
            .visible(state.viewing.scroll.ready_for(), state.room);
        let visible = (bands.start * across).min(self.count)..(bands.end * across).min(self.count);
        (self.props.subject, visible)
    }

    fn approaching(&self, state: &CollectionState) -> Approaches {
        if state.room <= 0.0 || self.count == 0 {
            return Approaches::default();
        }
        let content = state.spans.content();
        let offset = state
            .viewing
            .scroll
            .ready_for()
            .clamp(0.0, state.furthest(state.room));
        let reach = state.room * bar::APPROACH_ROOMS;
        let mark = hash_of((self.props.subject, self.count));
        Approaches {
            start: (offset <= reach).then_some(mark),
            end: (content - offset - state.room <= reach).then_some(mark),
        }
    }

    fn due(&self, state: &CollectionState) -> Due {
        let visible = self
            .props
            .on_visible
            .is_set()
            .then(|| self.visibility(state))
            .filter(|visibility| state.reported.as_ref() != Some(visibility));
        let approaches = (self.props.on_approach_start.is_set()
            || self.props.on_approach_end.is_set())
        .then(|| self.approaching(state))
        .filter(|approached| *approached != state.approached);
        Due {
            visible,
            approaches,
        }
    }

    fn report(&self, state: &mut CollectionState, ctx: &mut EventCtx<'_>) {
        let Due {
            visible,
            approaches,
        } = self.due(state);
        if let Some(visibility) = visible
            && let Some(on_visible) = self.props.on_visible.handler()
        {
            state.reported = Some(visibility.clone());
            ctx.call(on_visible, (visibility.1,));
        }
        if let Some(approached) = approaches {
            let was = std::mem::replace(&mut state.approached, approached);
            if approached.start.is_some() && approached.start != was.start {
                ctx.act(&self.props.on_approach_start, ());
            }
            if approached.end.is_some() && approached.end != was.end {
                ctx.act(&self.props.on_approach_end, ());
            }
        }
    }

    fn choose(&self, index: usize, modifiers: Modifiers, ctx: &mut EventCtx<'_>) {
        ctx.act(&self.props.on_focus, (index, modifiers));
        if let Some(on_select) = self.props.on_select.handler()
            && self.selection() != Some(index)
        {
            ctx.call(on_select, (index,));
        }
    }

    fn activate(&self, index: usize, ctx: &mut EventCtx<'_>) {
        ctx.act(&self.props.on_activate, (index,));
    }

    fn pressed(&self, state: &mut CollectionState, event: &Event, ctx: &mut EventCtx<'_>) {
        let Event::PointerPressed {
            button,
            modifiers,
            position,
        } = *event
        else {
            return;
        };
        if !ctx.bounds().contains(position) {
            return;
        }
        ctx.act(&self.props.press, (button, modifiers));
        if button != PointerButton::Primary {
            return;
        }
        let deferred = state.lifting.is_some_and(|lifting| lifting.deferred);
        ctx.set_handled();
        let body = self.body(ctx.room());
        let Some(index) = self
            .surface(state, body)
            .at(position)
            .filter(|index| self.reaches(*index))
        else {
            if self.sweeps() {
                self.begin_sweep(state, position, modifiers, body, ctx);
            }
            return;
        };
        if !deferred {
            self.choose(index, modifiers, ctx);
        }
        if ctx.presses() == 2 || self.props.activates_on_press {
            self.activate(index, ctx);
        }
    }

    fn keyed(&self, state: &mut CollectionState, event: &Event, ctx: &mut EventCtx<'_>) {
        let Event::KeyPressed { key, modifiers, .. } = *event else {
            return;
        };
        if ctx
            .answer(&self.props.on_key, (key, modifiers, self.selected_index()))
            .unwrap_or(false)
        {
            ctx.set_handled();
            return;
        }
        if self.typed_ahead(state, key, modifiers, ctx) {
            return;
        }
        let walked = self.walked(state, state.room);
        let Some(Some(index)) = walked.to(key, self.selected_index(), |index| self.reaches(index))
        else {
            if matches!(key, Key::Enter | Key::Space)
                && let Some(index) = self.selection()
            {
                ctx.set_handled();
                self.activate(index, ctx);
            }
            return;
        };
        self.land(state, index, modifiers, ctx);
    }

    fn typed_ahead(
        &self,
        state: &mut CollectionState,
        key: Key,
        modifiers: Modifiers,
        ctx: &mut EventCtx<'_>,
    ) -> bool {
        let Some(matches) = &self.props.typeahead else {
            return false;
        };
        let now = Instant::now();
        let Some(letter) = state.typeahead.letter(key, modifiers, now) else {
            return false;
        };
        ctx.set_handled();
        state.typeahead.push(letter, now);
        let found = state
            .typeahead
            .find(self.count, self.selected_index(), |index, typed| {
                self.reaches(index) && matches(index, typed)
            });
        if let Some(index) = found {
            self.land(state, index, Modifiers::NONE, ctx);
        }
        true
    }

    fn land(
        &self,
        state: &mut CollectionState,
        index: usize,
        modifiers: Modifiers,
        ctx: &mut EventCtx<'_>,
    ) {
        ctx.set_handled();
        self.aim_at_band(state, index / self.across(state).max(1), state.room);
        state.revealed = Some(self.seat_at(index));
        self.choose(index, modifiers, ctx);
        self.report(state, ctx);
        ctx.request_paint();
    }
}

#[derive(Clone, Copy, Debug)]
struct Hovered {
    index: usize,
    at: Point,
}

#[derive(Clone, Copy, Debug)]
struct Lifting {
    index: usize,
    from: Point,
    rect: Rect,
    modifiers: Modifiers,
    deferred: bool,
}

#[derive(Clone, Copy, Debug)]
struct Seat {
    index: usize,
    name: Option<u64>,
}

impl Seat {
    fn moved(self, from: Self) -> bool {
        match (self.name, from.name) {
            (Some(name), Some(was)) => name != was,
            _ => self.index != from.index,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Approaches {
    start: Option<u64>,
    end: Option<u64>,
}

struct Due {
    visible: Option<(u64, Range<usize>)>,
    approaches: Option<Approaches>,
}

impl Due {
    fn is_empty(&self) -> bool {
        self.visible.is_none() && self.approaches.is_none()
    }
}

#[derive(Clone, Copy, Debug)]
enum Kept {
    Top,
    Row { band: usize, screen: f32 },
}

#[derive(Debug, Default)]
#[doc(hidden)]
pub struct CollectionState {
    spans: Spans,
    viewing: Viewing,
    window: Range<usize>,
    across: usize,
    subject: Option<u64>,
    built: Option<u64>,
    breadth: f32,
    room: f32,
    shift: f32,
    lead: f32,
    origin: f32,
    kept: Option<Kept>,
    retries: u8,
    frame: Option<Instant>,
    typeahead: Typeahead,
    placing: bool,
    steady: bool,
    revealed: Option<Seat>,
    reported: Option<(u64, Range<usize>)>,
    approached: Approaches,
    hovered: Option<Hovered>,
    fills: Highlights,
    reported_content: f32,
    laid: Option<u64>,
    cells: FxHashSet<u64>,
    standing: FxHashSet<u64>,
    arrivals: FxHashSet<u64>,
    names: Vec<u64>,
    edges: Option<(u64, u64)>,
    previous: Option<Cells>,
    pending: Option<Shuffle>,
    ride: Option<Ride>,
    riders: Riders,
    hole: Option<u64>,
    generation: u64,
    keys: Keys,
    heading: Heading,
    ordering: Option<u64>,
    reordered: bool,
    lifting: Option<Lifting>,
    reordering: Reordering,
    sweeping: Sweeping,
}

impl CollectionState {
    fn following(&self) -> Following {
        match self.steady {
            true => Following::Gliding,
            false => Following::Pinned,
        }
    }

    fn furthest(&self, room: f32) -> f32 {
        bar::furthest(room, self.spans.content())
    }

    fn adopt(&mut self, place: Option<&Place>, subject: u64) {
        let Some(stand) = self.viewing.adopt(place, Some(subject)) else {
            return;
        };
        if let Some((band, within)) = stand.row {
            self.viewing.scroll.snap(self.spans.top(band) + within);
            self.kept = self.spans.is_guessed(band).then_some(Kept::Row {
                band,
                screen: -within,
            });
        }
        self.placing = true;
        self.steady = false;
    }

    fn publish(&mut self, place: Option<&Place>, room: f32, subject: u64) {
        if place.is_none() {
            return;
        }
        let offset = self.viewing.scroll.ready_for();
        let row = self.spans.measures().then(|| {
            let band = self.spans.at(offset);
            (band, offset - self.spans.top(band))
        });
        let stand = ScrollPosition {
            subject: Some(subject),
            row,
            ..self.viewing.scroll.stand(self.furthest(room), room)
        };
        self.viewing.scroll.publish(place, stand);
    }

    fn is_riding(&self) -> bool {
        self.pending.is_none() && self.ride.is_some()
    }

    fn is_pressed_in_flight(&self, seat: Seat) -> bool {
        seat.name.is_some_and(|name| {
            self.riders.is_pressed(name)
                && self
                    .riders
                    .shown(name)
                    .is_some_and(|shown| !shown.is_at_rest())
        })
    }

    fn settle(&mut self) {
        self.pending = None;
        self.ride = None;
        self.riders.clear();
        self.riders.forget_press();
    }

    fn respan<R>(&mut self, change: impl FnOnce(&mut Spans) -> R) -> R {
        let band = self.spans.at(self.viewing.scroll.rendered());
        let was = self.spans.top(band);
        let changed = change(&mut self.spans);
        self.viewing.scroll.shift(self.spans.top(band) - was);
        changed
    }

    fn hold(&mut self, kept: Kept) {
        let standing = match kept {
            Kept::Top => 0.0,
            Kept::Row { band, screen } => self.spans.top(band) - screen,
        };
        let scroll = &mut self.viewing.scroll;
        scroll.shift(standing - scroll.rendered());
    }

    fn keep(&mut self, anchor: ScrollAnchor) {
        let screen = self.lead + anchor.was;
        let stands = self.spans.top(self.window.start) + anchor.is;
        let scroll = &mut self.viewing.scroll;
        scroll.shift(stands - screen - scroll.drawn());
        if anchor.touched {
            self.viewing.settle(self.furthest(self.room));
        }
    }

    fn place_window(&mut self) {
        self.lead = self.spans.top(self.window.start) - self.viewing.scroll.drawn();
        self.shift = self.lead;
    }

    fn kept_band(&self) -> Option<usize> {
        match self.kept {
            Some(Kept::Row { band, .. }) if band < self.spans.count() => Some(band),
            _ => None,
        }
    }

    fn kept_child(&self) -> Option<usize> {
        let band = self.kept_band()?.checked_sub(self.window.start)?;
        (band < self.window.len()).then_some(band * self.across.max(1))
    }
}

impl Widget for Collection {
    type State = CollectionState;

    fn layout(&self) -> Layout {
        Layout::grid(self.lines.tracks(self.props.uniform))
            .scrolling(self.along())
            .padding(self.props.padding)
            .gap_exact(self.props.gap, self.props.gap)
            .size(Length::FILL, Length::HUG)
            .with(&self.style)
    }

    fn behavior(&self, state: &Self::State) -> Behavior {
        Behavior::CLIPS
            | Behavior::TRACKS_HOVER
            | Behavior::INTERCEPTS.when(state.viewing.is_coasting())
            | Behavior::FOCUSABLE.when(self.props.focusable)
            | Behavior::AUTOFOCUS.when(self.props.autofocus)
            | Behavior::TAKES_TAB.when(self.props.takes_tab)
    }

    fn surroundings(&self, env: &mut Env) {
        env.state_layer = match self.props.lit {
            true => StateLayer::Offered,
            false => StateLayer::Own,
        };
    }

    fn build(&self, state: &mut CollectionState) -> Vec<Element> {
        match self.reorder_view(state) {
            Some(shown) => shown.build_window(state),
            None => self.build_window(state),
        }
    }

    fn content_length(&self, state: &Self::State) -> Option<f32> {
        Some(state.spans.content())
    }

    fn children_offset(&self, state: &CollectionState, _bounds: Rect, _content: Size) -> Point {
        self.along().point(state.shift, 0.0)
    }

    fn scroll_anchor(&self, state: &CollectionState) -> Option<usize> {
        self.props.follow.then(|| state.kept_child()).flatten()
    }

    fn arranged(&self, state: &mut CollectionState, arranged: Arranged<'_>) -> bool {
        match self.shown(state) {
            Some(shown) => shown.arrange(state, arranged),
            None => self.arrange(state, arranged),
        }
    }

    fn paint(&self, state: &mut CollectionState, ctx: &mut PaintCtx<'_>) {
        self.carry_edges(state, ctx, self.body(ctx.room()));
        match self.shown(state) {
            Some(shown) => shown.paint_window(state, ctx),
            None => self.paint_window(state, ctx),
        }
    }

    fn reveal(
        &self,
        state: &mut CollectionState,
        room: Rect,
        _content: Size,
        rect: Rect,
        reveal: Reveal,
    ) -> bool {
        let body = self.body(room);
        let furthest = state.furthest(self.along().room(body));
        state
            .viewing
            .reveal(self.along(), body, rect, furthest, reveal)
    }

    fn event(&self, state: &mut CollectionState, event: &Event, ctx: &mut EventCtx<'_>) {
        if self.carried(state, event, self.body(ctx.room()), ctx) || state.reordering.previews() {
            return;
        }
        self.respond(state, event, ctx);
    }
}

impl Collection {
    fn build_window(&self, state: &mut CollectionState) -> Vec<Element> {
        state.reordered = match self.props.ordering {
            Some(ordering) => state
                .ordering
                .replace(ordering)
                .is_some_and(|was| was != ordering),
            None => false,
        };
        let across = self.across(state).max(1);
        let reflowed = std::mem::replace(&mut state.across, across) != across;
        let hole = self.hole();
        let rearranged = self.carry(state, across, reflowed, hole.or(state.hole));
        state.hole = hole;
        state.respan(|spans| spans.adopt(self.bands(across), self.guess(), self.pitch()));

        let room = match state.room > 0.0 {
            true => state.room,
            false => self.guess() * OPENING,
        };
        state.adopt(self.props.place.as_ref(), self.props.subject);
        if self.props.follow {
            let (furthest, following) = (state.furthest(room), state.following());
            state.viewing.seek_end(furthest, following);
        }
        let Sight { needed, ahead, .. } = self.sight(state, room);
        let built = match state.built == Some(self.props.subject) {
            true => state.window.clone(),
            false => 0..0,
        };
        let window = ahead.extend(needed, &built, rikka_ui::prefetch_deadline().is_some());
        let window = match state.is_riding() {
            true => reached(state.window.clone(), window),
            false => window,
        };
        let known = std::mem::replace(&mut state.window, window.clone());
        let known = match state.built.replace(self.props.subject) == Some(self.props.subject) {
            true => known,
            false => 0..0,
        };
        self.choreograph(state);
        self.remember_names(state, across);
        if state.is_riding()
            && let Some(ride) = &mut state.ride
        {
            ride.admit(state.window.clone(), &state.names, &state.spans);
        }
        let built = self.cells();
        let cells = (window.start * across)..(window.end * across).min(self.count);
        state.keys.adopt(self.made, cells.clone());
        if !self.rides(state) {
            return self.gliding(state, &built, cells, known, rearranged, across);
        }
        let mut elements = self.riding(state, &built, cells);
        elements.extend(self.ghosts(state, &built));
        state.previous = Some(built);
        elements
    }

    fn arrange(&self, state: &mut CollectionState, arranged: Arranged<'_>) -> bool {
        let along = self.along();
        let body = self.body(arranged.room());
        let breadth = along.across().room(body);
        let fresh = state.laid.is_some_and(|was| was != self.props.subject);
        let rewidened = (state.breadth - breadth).abs() > NUDGE;
        state.laid = Some(self.props.subject);
        if fresh {
            state.settle();
            state.spans.forget();
        }
        let shed = rewidened && std::mem::take(&mut state.heading) != Heading::Unknown;
        state.breadth = breadth;
        let room = along.room(body);
        if fresh || rewidened || (state.room - room).abs() > NUDGE {
            state.steady = false;
        }
        state.room = room;
        if state.across != self.across(state) {
            state.respan(Spans::forget);
            return true;
        }
        let remeasured = state.spans.measures() && self.measure(state, &arranged);
        let sought = self.scroll_anchor(state).is_some();
        match (state.kept.take(), arranged.anchor()) {
            (Some(kept), None) => state.hold(kept),
            (Some(kept), Some(_)) if !sought => state.hold(kept),
            (_, Some(anchor)) => state.keep(anchor),
            (None, None) => {}
        }
        state.place_window();
        let content = state.spans.content();
        let reported_content = (content - state.reported_content).abs() > NUDGE;
        state.reported_content = content;
        let sight = self.sight(state, state.room);
        let prefetches = rikka_ui::prefetch_deadline().is_some_and(|until| Instant::now() < until)
            && sight.lacks_ahead(&state.window);
        reported_content
            || (remeasured && state.ride.is_some())
            || !sight.holds(&state.window)
            || prefetches
            || shed
    }

    fn paint_window(&self, state: &mut CollectionState, ctx: &mut PaintCtx<'_>) {
        let along = self.along();
        let bounds = ctx.bounds();
        let body = self.body(ctx.room());

        let fresh = state.subject.is_some_and(|was| was != self.props.subject);
        state.subject = Some(self.props.subject);
        if fresh {
            state.viewing.opened();
            state.placing = true;
            state.steady = false;
        }
        state.adopt(self.props.place.as_ref(), self.props.subject);
        state.pending = None;
        state.arrivals.clear();
        state
            .viewing
            .swallows_next_reveal(std::mem::take(&mut state.placing));
        let arriving = state.frame.is_none();
        if state.frame != Some(ctx.now()) {
            state.frame = Some(ctx.now());
            state.retries = 0;
        }

        let revealing = self.seat();
        let reveal_pending = match (revealing, state.revealed) {
            (Some(seat), Some(was)) => seat.moved(was),
            (Some(_), None) => true,
            (None, _) => false,
        };
        state.revealed = revealing;
        if reveal_pending
            && let Some(seat) = revealing.filter(|seat| !state.is_pressed_in_flight(*seat))
        {
            match state.furthest(state.room) > 0.0 {
                true => self.aim_at_band(state, seat.index / state.across.max(1), state.room),
                false if arriving => {}
                false => ctx.reveal(self.surface(state, body).cell(seat.index), Reveal::Nearest),
            }
        }

        let furthest = state.furthest(state.room);
        state
            .viewing
            .heed(self.props.place.as_ref(), furthest, state.room);
        if self.props.follow {
            let following = state.following();
            state.viewing.follow(furthest, state.room, following);
        }

        self.follow_edges(state, ctx, body, furthest);
        let offset = state.viewing.advance(ctx, along, furthest);
        let travel = state.viewing.scroll.target() - offset;
        if travel.abs() > NUDGE {
            state.heading = Heading::from_travel(travel);
        }
        if !ctx.departing() {
            state.publish(self.props.place.as_ref(), state.room, self.props.subject);
        }
        state.place_window();
        state.shift = ctx.snap(state.lead);
        if let Some(ride) = state.ride.as_mut() {
            match state
                .riders
                .ride(ride, ctx.now(), &state.spans, offset, state.hole)
            {
                true => ctx.request_frame(),
                false => {
                    state.ride = None;
                    state.hovered = state
                        .hovered
                        .and_then(|hovered| self.hovered_at(state, body, hovered.at));
                    ctx.request_build();
                }
            }
        }

        if self.props.lit {
            self.light(state, ctx, body, offset);
        }
        if self.props.aimed.is_some() || state.fills.aiming() {
            self.paint_aim(state, ctx, body, offset);
        }
        self.paint_sweep(state, ctx, body);

        state.viewing.paint_bar(
            ctx,
            along,
            bar::track(along, bounds, body),
            state.spans.content(),
            offset,
        );

        let sight = self.sight(state, state.room);
        if sight.holds(&state.window) {
            state.retries = 0;
            state.steady = true;
        } else if state.retries < RETRIES {
            state.retries += 1;
            ctx.request_build();
        }
        if sight.lacks_ahead(&state.window) {
            ctx.request_prefetch();
        }
        if !ctx.departing() && !self.due(state).is_empty() {
            ctx.request_settled();
        }
    }

    fn respond(&self, state: &mut CollectionState, event: &Event, ctx: &mut EventCtx<'_>) {
        let along = self.along();
        let body = self.body(ctx.room());
        state.adopt(self.props.place.as_ref(), self.props.subject);
        self.report(state, ctx);
        if *event == Event::Settled {
            return;
        }
        if let Event::KeyPressed { .. } = event {
            state.riders.forget_press();
        }
        let halted = state.viewing.halts_on(event);
        if halted {
            ctx.request_paint();
        }

        let furthest = state.furthest(state.room);
        if state.viewing.grabbed(
            along,
            bar::track(along, ctx.bounds(), body),
            state.spans.content(),
            furthest,
            event,
            ctx,
        ) {
            state.retries = 0;
            return;
        }
        if halted {
            return;
        }
        if self.swept(state, event, body, ctx) {
            return;
        }
        if self.lifted(state, event, body, ctx) {
            return;
        }
        if let Some(on_pointer) = &self.props.on_pointer {
            let surface = self.surface(state, body);
            if on_pointer(event, ctx, &surface) {
                return;
            }
        }

        match event {
            Event::PointerPressed { .. } => self.pressed(state, event, ctx),
            Event::KeyPressed { .. } => self.keyed(state, event, ctx),
            Event::PointerMoved(position) if self.props.lit => {
                let under = self.hovered_at(state, body, *position);
                let was = std::mem::replace(&mut state.hovered, under);
                if was.map(|was| was.index) != under.map(|under| under.index) {
                    ctx.request_paint();
                }
            }
            Event::PointerExited if state.hovered.is_some() => {
                state.hovered = None;
                ctx.request_paint();
            }
            Event::Scroll { delta, source, .. } => {
                let travel = bar::travel(along, *delta, *source);
                if !state.viewing.scrolled(travel, *source, furthest) {
                    return;
                }
                state.heading = Heading::from_travel(travel);
                state.retries = 0;
                state.hovered = None;
                self.report(state, ctx);
                ctx.request_paint();
                ctx.set_handled();
            }
            _ => {}
        }
    }
}

struct Sight {
    needed: Range<usize>,
    ahead: Ahead,
    riding: bool,
}

impl Sight {
    fn holds(&self, window: &Range<usize>) -> bool {
        let allowed = self.ahead.around(&self.needed);
        window.start <= self.needed.start
            && window.end >= self.needed.end
            && (self.riding || window.len() <= allowed.len().saturating_mul(SPARE))
    }

    fn lacks_ahead(&self, window: &Range<usize>) -> bool {
        self.ahead.lacks(window)
    }
}

impl Collection {
    fn sight(&self, state: &CollectionState, room: f32) -> Sight {
        let furthest = state.furthest(room);
        let scroll = &state.viewing.scroll;
        let around = |offset: f32| state.spans.visible_range(offset.clamp(0.0, furthest), room);
        let aimed = around(scroll.ready_for());
        let shown = reached(around(scroll.rendered()), aimed.clone());
        let needed = match state.kept_band() {
            Some(band) => shown.start.min(band)..shown.end.max(band + 1),
            None => shown,
        };
        let heading = match state.heading {
            Heading::Forward if bar::at_end(scroll.ready_for(), furthest) => Heading::Back,
            heading => heading,
        };
        Sight {
            needed,
            ahead: Ahead::new(&state.spans, &aimed, heading, room),
            riding: state.is_riding(),
        }
    }

    fn carry(
        &self,
        state: &mut CollectionState,
        across: usize,
        reflowed: bool,
        held: Option<u64>,
    ) -> bool {
        let Some(named) = &self.props.named else {
            state.settle();
            return false;
        };
        if reflowed || state.built != Some(self.props.subject) {
            state.settle();
            return false;
        }
        let bands = self.bands(across);
        let name = |band: usize| named(band * across);
        let changed = bands != state.spans.count()
            || state
                .window
                .clone()
                .zip(&state.names)
                .any(|(band, was)| band >= bands || name(band) != *was);
        if !changed {
            return false;
        }
        let change = Change {
            bands,
            name: &name,
            held,
            focused: self.selected_index().map(|index| index / across),
            follow: self.props.follow,
            gravity: self.props.gravity,
        };
        let rides =
            self.rides(state) && self.rearrangement(state) == Rearrange::Ride && !self.props.follow;
        match state.reshuffle(&change) {
            Some(shuffle) if rides => state.pending = Some(shuffle),
            _ => state.settle(),
        }
        true
    }

    fn choreograph(&self, state: &mut CollectionState) {
        let (Some(shuffle), Some(named)) = (&state.pending, &self.props.named) else {
            return;
        };
        let stage = Stage {
            spans: &state.spans,
            offset: state.viewing.scroll.rendered(),
            room: state.room,
            window: state.window.clone(),
            hole: state.hole,
        };
        state.ride = shuffle.ride(&stage, &|index| named(index));
        if state.ride.is_none() {
            state.riders.clear();
        }
    }

    fn rides(&self, state: &CollectionState) -> bool {
        self.props.named.is_some()
            && self.rearrangement(state) != Rearrange::Glide
            && matches!(self.lines, Lines::Down | Lines::Across)
    }

    fn rearrangement(&self, state: &CollectionState) -> Rearrange {
        match state.reordered {
            true => Rearrange::Glide,
            false => self.props.rearrange,
        }
    }

    fn named_key(&self, name: u64) -> u64 {
        hash_of((self.props.subject, "named", name))
    }

    fn gliding(
        &self,
        state: &mut CollectionState,
        built: &Cells,
        cells: Range<usize>,
        known: Range<usize>,
        rearranged: bool,
        across: usize,
    ) -> Vec<Element> {
        let fades = !self.props.follow;
        let keeps = rikka_ui::can_retain();
        std::mem::swap(&mut state.cells, &mut state.standing);
        state.cells.clear();
        let mut band = (usize::MAX, 0.0);
        cells
            .map(|index| {
                let at = index / across;
                if at != band.0 {
                    band = (at, state.spans.top(at));
                }
                let along = band.1 - state.origin;
                let name = self.props.named.as_ref().map(|named| named(index));
                let place = hash_of((along.to_bits(), name));
                if keeps
                    && let Some(key) = built
                        .retained_key(index, place, &state.keys)
                        .map(|key| name.map_or(key, |name| self.named_key(name)))
                    && retains(&state.standing, &mut state.cells, key)
                {
                    return Element::retained(key);
                }
                let (content, key) = built.seat(index, place, &mut state.keys);
                let key = name.map_or(key, |name| self.named_key(name));
                let entered = match name {
                    Some(_) => rearranged,
                    None => known.contains(&at),
                };
                if fades && entered && !state.standing.contains(&key) {
                    state.arrivals.insert(key);
                }
                state.cells.insert(key);
                AnimatedPosition::default()
                    .along(self.along())
                    .anchored(index, along)
                    .arriving(state.arrivals.contains(&key))
                    .seating(content)
                    .keyed(key)
            })
            .collect()
    }

    fn riding(
        &self,
        state: &mut CollectionState,
        built: &Cells,
        cells: Range<usize>,
    ) -> Vec<Element> {
        let riding = state.ride.as_ref().map(|_| state.generation);
        let keeps = rikka_ui::can_retain();
        let along = self.along();
        let corner = along.coord(self.corner());
        std::mem::swap(&mut state.cells, &mut state.standing);
        state.cells.clear();
        let CollectionState {
            names,
            riders,
            keys,
            spans,
            window,
            cells: emitted,
            standing,
            ..
        } = state;
        let start = spans.top(window.start);
        cells
            .zip(names.iter().copied())
            .map(|(index, name)| {
                let key = self.named_key(name);
                let home = corner + spans.top(index) - start;
                let place = hash_of((name, riding, riding.map(|_| home.to_bits())));
                if keeps
                    && built.retained_key(index, place, keys).is_some()
                    && retains(standing, emitted, key)
                {
                    return Element::retained(key);
                }
                emitted.insert(key);
                let (content, _) = built.seat(index, place, keys);
                Rider::new(riders, riding, name, along, home)
                    .seating(content)
                    .keyed(key)
            })
            .collect()
    }

    fn ghosts(&self, state: &CollectionState, built: &Cells) -> Vec<Element> {
        let Some(ride) = &state.ride else {
            return Vec::new();
        };
        let along = self.along();
        let start = state.spans.top(state.window.start);
        let corner = self.corner();
        ride.ghosts
            .iter()
            .filter_map(|ghost| {
                let (top, _) = ride.seat(ghost, &state.spans)?;
                let content = ghost.cells.as_ref().unwrap_or(built).content(ghost.index);
                let home = along.coord(corner) + top - start;
                let riding = Some(state.generation);
                let rider = Rider::new(&state.riders, riding, ghost.id, along, home)
                    .placed(along.across().coord(corner), state.breadth);
                Some(rider.seating(content).keyed(ghost.id))
            })
            .collect()
    }

    fn paint_aim(
        &self,
        state: &mut CollectionState,
        ctx: &mut PaintCtx<'_>,
        body: Rect,
        offset: f32,
    ) {
        let surface = self.surface_at(&state.spans, state.across.max(1), body, offset);
        let aimed = self
            .props
            .aimed
            .filter(|index| *index < self.count)
            .map(|index| (index, surface.cell(index)));
        state.fills.aim(ctx, self.along(), aimed);
    }

    fn light(&self, state: &mut CollectionState, ctx: &mut PaintCtx<'_>, body: Rect, offset: f32) {
        let along = self.along();
        let chosen = self.selection();
        let across = state.across.max(1);
        let CollectionState {
            spans,
            fills,
            hovered,
            ride,
            riders,
            window,
            ..
        } = state;
        let surface = self.surface_at(spans, across, body, offset);
        let hovered = hovered
            .map(|hovered| hovered.index)
            .filter(|index| *index < self.count);
        let (Some(ride), Some(named)) = (ride.as_ref(), &self.props.named) else {
            fills.paint(ctx, along, |cell| surface.cell(cell), chosen, hovered);
            return;
        };
        let resting = hovered
            .filter(|index| chosen != Some(*index))
            .map(|index| (index, surface.cell(index)))
            .filter(|(index, cell)| {
                riders
                    .shown(named(*index))
                    .is_none_or(|shown| shown.is_whole_at_rest(along.room(*cell)))
            });
        fills.paint_riding(ctx, along, resting);
        let mut pills: Vec<(Rect, DriftState)> = Vec::new();
        if let Some(index) = chosen.filter(|index| window.contains(index))
            && let Some(shown) = riders.shown(named(index))
        {
            pills.push((surface.cell(index), shown));
        }
        for ghost in &ride.ghosts {
            let chooses = match &ghost.cells {
                Some(cells) => cells.chooses(ghost.index),
                None => chosen == Some(ghost.index),
            };
            let (Some((top, extent)), Some(shown)) =
                (ride.seat(ghost, spans), riders.shown(ghost.id))
            else {
                continue;
            };
            if chooses {
                let extent = (extent - self.props.gap).max(0.0);
                let rect = along.rect(body.origin, top - offset, extent, 0.0, surface.breadth);
                pills.push((rect, shown));
            }
        }
        let bounds = ctx.bounds();
        let (near, far) = (
            along.coord(bounds.origin),
            along.coord(bounds.origin) + along.room(bounds),
        );
        for (rect, shown) in pills {
            let until = (along.coord(rect.origin) + shown.until).min(far);
            let clip = along.rect(
                bounds.origin,
                0.0,
                (until - near).max(0.0),
                0.0,
                along.across().room(bounds),
            );
            highlight::paint_selection(ctx, rect.translate(along.point(shown.drift, 0.0)), clip);
        }
    }

    fn remember_names(&self, state: &mut CollectionState, across: usize) {
        state.names.clear();
        if let Some(named) = &self.props.named {
            let window = state.window.clone();
            state.names.extend(window.map(|band| named(band * across)));
        }
        state.edges = self
            .props
            .named
            .as_ref()
            .filter(|_| self.count > 0)
            .map(|named| (named(0), named(self.count - 1)));
    }

    fn measure(&self, state: &mut CollectionState, arranged: &Arranged<'_>) -> bool {
        let along = self.along();
        let across = state.across.max(1);
        let window = state.window.clone();
        state.respan(|spans| {
            let mut remeasured = false;
            for (slot, band) in window.enumerate() {
                let extent = (0..across)
                    .map_while(|line| arranged.child_rect(slot * across + line))
                    .map(|rect| along.room(rect))
                    .reduce(f32::max);
                let Some(extent) = extent else {
                    break;
                };
                remeasured |= spans.measured(band, extent + self.props.gap);
            }
            remeasured
        })
    }
}

macro_rules! collection_methods {
    () => {
        pub fn selected(mut self, selected: impl Into<Option<usize>>) -> Self {
            self.props.selected = selected.into();
            self
        }

        pub fn uniform(mut self, extent: impl Into<::rikka_ui::Length>) -> Self {
            self.props.uniform = extent.into().fixed().map(|extent| extent.max(1.0));
            self
        }

        pub fn estimate(mut self, estimate: impl Into<::rikka_ui::Length>) -> Self {
            self.props.estimate = estimate.into().fixed().map(|estimate| estimate.max(1.0));
            self
        }

        pub fn gap(mut self, gap: impl Into<::rikka_ui::Space>) -> Self {
            self.props.gap = gap.into().px();
            self
        }

        pub fn padding(mut self, padding: impl Into<::rikka_ui::Inset>) -> Self {
            self.props.padding = padding.into();
            self
        }

        pub fn follow(mut self, follow: bool) -> Self {
            self.props.follow = follow;
            self
        }

        pub fn shows(mut self, subject: impl ::std::hash::Hash) -> Self {
            self.props.subject = ::rikka_ui::hash_of(subject);
            self
        }

        pub fn focus(mut self, focus: impl Into<Option<usize>>) -> Self {
            self.props.focus = focus.into();
            self.props.focusable = true;
            self
        }

        pub fn reveals(mut self, reveal: impl Into<Option<usize>>) -> Self {
            self.props.reveal = reveal.into();
            self
        }

        pub fn place(mut self, place: &::rikka_ui::Place) -> Self {
            self.props.place = Some(place.clone());
            self
        }

        pub fn named(mut self, named: impl Fn(usize) -> u64 + 'static) -> Self {
            self.props.named = Some(::std::rc::Rc::new(named));
            self
        }

        pub fn memo(
            mut self,
            version: impl Fn(usize) -> Option<::rikka_ui::Version> + 'static,
        ) -> Self {
            self.props.memo = Some(::std::rc::Rc::new(version));
            self
        }

        pub fn reachable(mut self, reachable: impl Fn(usize) -> bool + 'static) -> Self {
            self.props.reachable = Some(::std::rc::Rc::new(reachable));
            self
        }

        pub fn on_select<Marker>(
            mut self,
            on_select: impl ::rikka_ui::IntoHandler<(usize,), (), Marker>,
        ) -> Self {
            self.props.on_select = ::rikka_ui::Action::new(on_select);
            self.props.focusable = true;
            self
        }

        pub fn on_activate<Marker>(
            mut self,
            on_activate: impl ::rikka_ui::IntoHandler<(usize,), (), Marker>,
        ) -> Self {
            self.props.on_activate = ::rikka_ui::Action::new(on_activate);
            self
        }

        pub fn activates_on_press(mut self, activates: bool) -> Self {
            self.props.activates_on_press = activates;
            self
        }

        pub fn on_focus<Marker>(
            mut self,
            on_focus: impl ::rikka_ui::IntoHandler<(usize, ::rikka_ui::Modifiers), (), Marker>,
        ) -> Self {
            self.props.on_focus = ::rikka_ui::Action::new(on_focus);
            self.props.focusable = true;
            self
        }

        pub fn on_key<Marker>(
            mut self,
            on_key: impl ::rikka_ui::IntoHandler<
                (::rikka_ui::Key, ::rikka_ui::Modifiers, Option<usize>),
                bool,
                Marker,
            >,
        ) -> Self {
            self.props.on_key = ::rikka_ui::Action::new(on_key);
            self.props.focusable = true;
            self
        }

        pub fn on_press<Marker>(
            mut self,
            press: impl ::rikka_ui::IntoHandler<
                (::rikka_ui::PointerButton, ::rikka_ui::Modifiers),
                (),
                Marker,
            >,
        ) -> Self {
            self.props.press = ::rikka_ui::Action::new(press);
            self
        }

        pub fn on_marquee<Marker>(
            mut self,
            on_marquee: impl ::rikka_ui::IntoHandler<($crate::MarqueeChange,), (), Marker>,
        ) -> Self {
            self.props.on_marquee = ::rikka_ui::Action::new(on_marquee);
            self
        }

        pub fn drags(
            mut self,
            drags: impl Fn(usize, &::rikka_theme::Theme) -> Option<::rikka_ui::DragStart> + 'static,
        ) -> Self {
            self.props.drags = Some(::std::rc::Rc::new(drags));
            self
        }

        pub fn reorders(mut self, lift: impl Fn(usize) -> Option<$crate::Lift> + 'static) -> Self {
            self.props.lifts = Some(::std::rc::Rc::new(lift));
            self
        }

        pub fn on_reorder<Marker>(
            mut self,
            on_reorder: impl ::rikka_ui::IntoHandler<($crate::Reordered,), (), Marker>,
        ) -> Self {
            self.props.on_reorder = ::rikka_ui::Action::new(on_reorder);
            self
        }

        pub fn on_drop_onto<Marker>(
            mut self,
            on_drop_onto: impl ::rikka_ui::IntoHandler<($crate::DroppedOnto,), (), Marker>,
        ) -> Self {
            self.props.on_drop_onto = ::rikka_ui::Action::new(on_drop_onto);
            self
        }

        pub fn on_pointer(
            mut self,
            on_pointer: impl Fn(
                &::rikka_ui::Event,
                &mut ::rikka_ui::EventCtx<'_>,
                &$crate::Surface<'_>,
            ) -> bool
            + 'static,
        ) -> Self {
            self.props.on_pointer = Some(::std::rc::Rc::new(on_pointer));
            self
        }

        pub fn typeahead(
            mut self,
            matches: impl Fn(usize, &$crate::Typed<'_>) -> bool + 'static,
        ) -> Self {
            self.props.typeahead = Some(::std::rc::Rc::new(matches));
            self.props.focusable = true;
            self
        }

        pub fn on_visible<Marker>(
            mut self,
            on_visible: impl ::rikka_ui::IntoHandler<(::std::ops::Range<usize>,), (), Marker>,
        ) -> Self {
            self.props.on_visible = ::rikka_ui::Action::new(on_visible);
            self
        }

        pub fn on_approach_start<Marker>(
            mut self,
            approach: impl ::rikka_ui::IntoHandler<(), (), Marker>,
        ) -> Self {
            self.props.on_approach_start = ::rikka_ui::Action::new(approach);
            self
        }

        pub fn on_approach_end<Marker>(
            mut self,
            approach: impl ::rikka_ui::IntoHandler<(), (), Marker>,
        ) -> Self {
            self.props.on_approach_end = ::rikka_ui::Action::new(approach);
            self
        }

        pub fn gravity(mut self, gravity: $crate::Gravity) -> Self {
            self.props.gravity = gravity;
            self
        }

        pub fn focusable(mut self, focusable: bool) -> Self {
            self.props.focusable = focusable;
            self
        }

        pub fn autofocus(mut self, autofocus: bool) -> Self {
            self.props.autofocus = autofocus;
            self.props.focusable = true;
            self
        }

        pub fn takes_tab(mut self, takes_tab: bool) -> Self {
            self.props.takes_tab = takes_tab;
            self
        }

        pub fn lit(mut self, lit: bool) -> Self {
            self.props.lit = lit;
            self
        }

        pub fn rearrange(mut self, rearrange: $crate::Rearrange) -> Self {
            self.props.rearrange = rearrange;
            self
        }

        pub fn orders_by(mut self, ordering: impl ::std::hash::Hash) -> Self {
            self.props.ordering = Some(::rikka_ui::hash_of(ordering));
            self
        }
    };
}

pub(crate) use collection_methods;
