mod menu;
mod paint;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use animator_sound::{Arrangement, ClipId, TrackId};
use animator_timeline::{ScrollAxis, Timeline};
use animator_transport::Transport;
use rikka_app::prelude::*;
use rikka_timeline::{ScrollExtent, ScrollTrack, paint_thumb};
use rikka_ui::scroll::EdgeScroll;
use rikka_ui::{Accept, DRAG_SLOP, DragOffer};

use crate::board::SoundBoard;
use crate::editing::Reach;
use crate::geometry::{ClipPart, Frame, Target, hit};
use crate::gesture::{Grip, Outcome, toggle_key};
use crate::snap::{SNAP_REACH, Snap};

const URI_LIST: &str = "text/uri-list";
const THUMB_INSET: f32 = 2.0;

pub(crate) struct Lanes {
    arrangement: Arc<Arrangement>,
    chosen: Option<TrackId>,
    timeline: Timeline,
    transport: Transport,
    board: SoundBoard,
    pastes: bool,
    reach: Reach,
}

#[derive(Debug)]
enum Grab {
    Grip {
        grip: Grip,
        from: Point,
        moved: bool,
    },
    Scrub,
    Pan(Point),
    Slide {
        axis: ScrollAxis,
        grip: f32,
    },
}

#[derive(Debug, Default)]
pub(crate) struct LanesState {
    grab: Option<Grab>,
    lit: Option<Target>,
    shift: bool,
    menu: ContextMenu,
    pointer: Point,
    edge: EdgeScroll,
    dropping: Option<(TrackId, f64)>,
    seen: BTreeMap<ClipId, (Rect, usize)>,
    ghosts: Vec<(ClipId, Rect, usize)>,
    painted: bool,
}

impl Lanes {
    pub(crate) fn new(
        arrangement: Arc<Arrangement>,
        chosen: Option<TrackId>,
        timeline: &Timeline,
        transport: &Transport,
        board: &SoundBoard,
        pastes: bool,
        reach: Reach,
    ) -> Self {
        Self {
            arrangement,
            chosen,
            timeline: timeline.clone(),
            transport: transport.clone(),
            board: board.clone(),
            pastes,
            reach,
        }
    }

    fn pick(&self, picked: BTreeSet<ClipId>) {
        if !picked.is_empty() {
            self.timeline.pick(Default::default());
        }
        self.board.pick(picked);
    }

    fn frame(&self, bounds: Rect) -> Frame {
        Frame::new(self.timeline.geometry(bounds), self.board.top())
    }

    fn snap(&self, state: &LanesState, frame: &Frame, moving: &BTreeSet<ClipId>) -> Snap {
        match self.board.snaps() && !state.shift {
            true => Snap::around(
                &self.arrangement,
                f64::from(self.transport.time()),
                moving,
                f64::from(SNAP_REACH) * frame.seconds_per_pixel(),
            ),
            false => Snap::off(),
        }
    }

    fn grip_snap(&self, state: &LanesState, frame: &Frame) -> Option<Snap> {
        let Some(Grab::Grip { grip, .. }) = &state.grab else {
            return None;
        };
        let moving = match grip.moves_clips() {
            true => self.board.picked(),
            false => BTreeSet::new(),
        };
        Some(self.snap(state, frame, &moving))
    }

    fn follow_edges(&self, state: &mut LanesState, bounds: Rect, ctx: &mut PaintCtx<'_>) {
        let axes = match &state.grab {
            Some(Grab::Grip {
                grip, moved: true, ..
            }) => grip.edge_axes(),
            _ => None,
        };
        let Some(axes) = axes else {
            state.edge.stop();
            return;
        };
        let frame = self.frame(bounds);
        let Some(travel) = state
            .edge
            .step(frame.lanes(), state.pointer, axes, ctx.now())
        else {
            return;
        };
        if travel == Point::ZERO {
            ctx.request_frame();
            return;
        }
        self.timeline.scroll(travel.x, 0.0);
        self.board
            .scroll_to(frame.top + travel.y, self.arrangement.tracks().len());
        let scrolled = self.frame(bounds);
        if scrolled == frame {
            state.edge.stop();
            return;
        }
        let pointer = state.pointer;
        let snap = self.grip_snap(state, &scrolled);
        if let (Some(Grab::Grip { grip, .. }), Some(snap)) = (&mut state.grab, snap) {
            grip.drag(&scrolled, &self.arrangement, pointer, &snap);
        }
        ctx.request_frame();
    }

    fn rows(&self, frame: &Frame) -> ScrollExtent {
        ScrollExtent {
            at: f64::from(frame.top),
            shown: f64::from(frame.lanes().height()),
            content: f64::from(frame.content_height(self.arrangement.tracks().len())),
        }
    }

    fn scrollbar(&self, frame: &Frame, axis: ScrollAxis) -> ScrollTrack {
        let lane = frame.axis.scrollbar_track(axis);
        let (from, length, extent) = match axis {
            ScrollAxis::Time => (
                lane.x(),
                lane.width(),
                self.timeline.extent(ScrollAxis::Time),
            ),
            ScrollAxis::Rows => (lane.y(), lane.height(), self.rows(frame)),
        };
        ScrollTrack {
            extent,
            from: from + THUMB_INSET,
            length: (length - THUMB_INSET * 2.0).max(0.0),
        }
    }

    fn scrollbar_at(&self, frame: &Frame, at: Point) -> Option<ScrollAxis> {
        [ScrollAxis::Time, ScrollAxis::Rows]
            .into_iter()
            .find(|axis| frame.axis.scrollbar_track(*axis).contains(at))
    }

    fn slide(&self, axis: ScrollAxis, at: f64) {
        match axis {
            ScrollAxis::Time => self.timeline.slide(ScrollAxis::Time, at),
            ScrollAxis::Rows => self
                .board
                .scroll_to(at as f32, self.arrangement.tracks().len()),
        }
    }

    fn scrub(&self, x: f32, frame: &Frame) {
        let at = frame.axis.frame_at(x).round().max(0.0) as u32;
        if self.transport.is_playing() {
            self.transport.pause();
        }
        self.transport.seek_frame(at);
    }

    fn press(
        &self,
        state: &mut LanesState,
        frame: &Frame,
        at: Point,
        modifiers: Modifiers,
        ctx: &mut EventCtx<'_>,
    ) -> Option<Grab> {
        let target = hit(frame, &self.arrangement, at);
        if let Some(track) = target.track()
            && self.chosen != Some(track)
        {
            ctx.call(
                &self
                    .reach
                    .act_with(|editing, track: TrackId| editing.choose_track(track)),
                (track,),
            );
        }
        if modifiers.control
            && let Some(outcome) = toggle_key(&self.arrangement, target, frame, at)
        {
            self.settle(outcome, ctx);
            return None;
        }
        let picked = self.board.picked();
        if let Target::Clip {
            clip,
            part: ClipPart::Body,
            ..
        } = target
        {
            if modifiers.control {
                let mut toggled = picked;
                if !toggled.remove(&clip) {
                    toggled.insert(clip);
                }
                self.pick(toggled);
                return None;
            }
            if !picked.contains(&clip) {
                self.pick(BTreeSet::from([clip]));
            }
        }
        let picked = self.board.picked();
        let grip = Grip::press(frame, &self.arrangement, &picked, at, modifiers.control)?;
        state.shift = modifiers.shift;
        state.pointer = at;
        Some(Grab::Grip {
            grip,
            from: at,
            moved: false,
        })
    }

    fn settle(&self, outcome: Outcome, ctx: &mut EventCtx<'_>) {
        match outcome {
            Outcome::Sound(edit) => {
                ctx.call(
                    &self
                        .reach
                        .act_with(|editing, edit| editing.edit_sound(edit)),
                    (edit,),
                );
            }
            Outcome::Volume { track, edit } => {
                ctx.call(
                    &self
                        .reach
                        .act_with_pair(|editing, track, edit| editing.edit_volume(track, edit)),
                    (track, edit),
                );
            }
            Outcome::Pick(picked) => self.pick(picked),
        }
    }

    fn release(&self, state: &mut LanesState, frame: &Frame, ctx: &mut EventCtx<'_>) {
        let Some(grab) = state.grab.take() else {
            return;
        };
        ctx.release_pointer();
        ctx.request_paint();
        let Grab::Grip { grip, moved, .. } = grab else {
            return;
        };
        if !moved {
            if grip.area(frame).is_some() && !state.shift {
                self.board.pick(BTreeSet::new());
            }
            return;
        }
        if let Some(outcome) = grip.outcome(frame, &self.arrangement) {
            self.settle(outcome, ctx);
        }
    }

    fn wheel(&self, frame: &Frame, at: Point, delta: ScrollDelta, modifiers: Modifiers) -> bool {
        let offset = delta.offset();
        let on_time = at.y < frame.lanes().min_y()
            || frame.axis.scrollbar_track(ScrollAxis::Time).contains(at);
        if modifiers.control || modifiers.alt {
            let x = at.x.max(frame.lanes().min_x());
            self.timeline
                .zoom_notches(delta.zoom(), x, frame.axis.bounds);
        } else if modifiers.shift || on_time {
            self.timeline.scroll(offset.y + offset.x, 0.0);
        } else {
            if offset.x != 0.0 {
                self.timeline.scroll(offset.x, 0.0);
            }
            self.board
                .scroll_to(frame.top + offset.y, self.arrangement.tracks().len());
        }
        true
    }

    fn light(
        &self,
        state: &mut LanesState,
        frame: &Frame,
        at: Option<Point>,
        ctx: &mut EventCtx<'_>,
    ) {
        let lit = at.map(|at| hit(frame, &self.arrangement, at));
        let lit = lit.filter(|target| *target != Target::Empty);
        let normalized = lit.map(|target| match target {
            Target::Volume { track, .. } => Target::Volume { track, time: 0.0 },
            Target::Lane { track, .. } => Target::Lane { track, time: 0.0 },
            other => other,
        });
        if state.lit != normalized {
            state.lit = normalized;
            ctx.request_paint();
        }
    }

    fn drop_spot(&self, frame: &Frame, at: Point) -> Option<(TrackId, f64)> {
        if !frame.lanes().contains(at) {
            return None;
        }
        let tracks = self.arrangement.tracks();
        let index = frame.track_at(at.y, tracks.len())?;
        Some((tracks[index].id(), frame.time_at(at.x).max(0.0)))
    }

    fn remember(&self, state: &mut LanesState, frame: &Frame) {
        let mut now = BTreeMap::new();
        for (index, track) in self.arrangement.tracks().iter().enumerate() {
            for clip in track.clips() {
                now.insert(clip.id(), (frame.clip(index, clip), index));
            }
        }
        for (id, (rect, index)) in &state.seen {
            if !now.contains_key(id) {
                state.ghosts.push((*id, *rect, *index));
            }
        }
        state.ghosts.retain(|(id, ..)| !now.contains_key(id));
        state.seen = now;
    }
}

impl Widget for Lanes {
    type State = LanesState;

    fn paint(&self, state: &mut LanesState, ctx: &mut PaintCtx<'_>) {
        let bounds = ctx.bounds();
        self.timeline.measured_time(bounds);
        let room = self.timeline.geometry(bounds).keys().height();
        self.board.measured(room, self.arrangement.tracks().len());
        self.follow_edges(state, bounds, ctx);
        let geometry = self.timeline.geometry(bounds);
        let frame = self.frame(bounds);
        let preview = match &state.grab {
            Some(Grab::Grip {
                grip, moved: true, ..
            }) => grip
                .outcome(&frame, &self.arrangement)
                .and_then(|outcome| outcome.preview(&self.arrangement)),
            _ => None,
        };
        let dragged: BTreeSet<ClipId> = match &state.grab {
            Some(Grab::Grip {
                grip, moved: true, ..
            }) if grip.moves_clips() => self.board.picked(),
            Some(Grab::Grip { moved: true, .. }) => self
                .arrangement
                .tracks()
                .iter()
                .flat_map(|track| track.clips().iter().map(|clip| clip.id()))
                .collect(),
            _ => BTreeSet::new(),
        };
        let shown = preview.as_ref().unwrap_or(self.arrangement.as_ref());
        let picked = self.board.picked();
        paint::backdrop(ctx, &geometry);
        let scene = paint::Scene {
            frame,
            shown,
            chosen: self.chosen,
            picked: &picked,
            lit: state.lit.filter(|_| state.grab.is_none()),
            dragged: &dragged,
            reorder: self.board.reorder(),
            first: !state.painted,
            transport: &self.transport,
        };
        paint::tracks(ctx, &scene);
        paint::empty(ctx, frame.lanes(), self.arrangement.is_empty());
        if preview.is_none() {
            self.remember(state, &frame);
        }
        let gone = paint::ghosts(ctx, &state.ghosts, frame.lanes());
        state.ghosts.retain(|(id, ..)| !gone.contains(id));
        if let Some((track, time)) = state.dropping
            && let Some(index) = self
                .arrangement
                .tracks()
                .iter()
                .position(|held| held.id() == track)
        {
            paint::drop_mark(ctx, &frame, index, time);
        }
        if let Some(Grab::Grip { grip, .. }) = &state.grab
            && let Some(area) = grip.area(&frame)
        {
            paint::selection(ctx, &geometry, area);
        }
        paint::ruler(ctx, &geometry, self.timeline.length());
        paint::edges(ctx, &geometry);
        let sliding = match &state.grab {
            Some(Grab::Slide { axis, .. }) => Some(*axis),
            _ => None,
        };
        for axis in [ScrollAxis::Time, ScrollAxis::Rows] {
            let scrollbar = self.scrollbar(&frame, axis);
            if scrollbar.extent.scrolls() {
                paint_thumb(
                    ctx,
                    frame.axis.scrollbar_track(axis),
                    axis.orientation(),
                    scrollbar.thumb(),
                    sliding == Some(axis),
                );
            }
        }
        state.menu.paint(ctx);
        state.painted = true;
    }

    fn event(&self, state: &mut LanesState, event: &Event, ctx: &mut EventCtx<'_>) {
        if state.menu.event(event, ctx) {
            return;
        }
        let bounds = ctx.bounds();
        let frame = self.frame(bounds);
        match event {
            Event::PointerPressed {
                position,
                button,
                modifiers,
            } => {
                let at = *position;
                if state.grab.is_some() {
                    return;
                }
                let grab = match button {
                    PointerButton::Middle => Some(Grab::Pan(at)),
                    PointerButton::Secondary if frame.lanes().contains(at) => {
                        let target = hit(&frame, &self.arrangement, at);
                        if let Target::Clip { clip, .. } = target
                            && !self.board.picked().contains(&clip)
                        {
                            self.pick(BTreeSet::from([clip]));
                        }
                        if let Some(track) = target.track() {
                            ctx.call(
                                &self.reach.act_with(|editing, track: TrackId| {
                                    editing.choose_track(track)
                                }),
                                (track,),
                            );
                        }
                        let items = menu::items(
                            self.reach,
                            &self.arrangement,
                            &frame,
                            target,
                            at,
                            self.pastes,
                        );
                        state.menu.open(items, at, ctx);
                        ctx.set_handled();
                        None
                    }
                    PointerButton::Primary => match self.scrollbar_at(&frame, at) {
                        Some(axis) => {
                            let scrollbar = self.scrollbar(&frame, axis);
                            scrollbar.extent.scrolls().then(|| {
                                let reading = match axis {
                                    ScrollAxis::Time => at.x,
                                    ScrollAxis::Rows => at.y,
                                };
                                let grip = scrollbar.grip(reading);
                                self.slide(axis, scrollbar.at_for(reading - grip));
                                Grab::Slide { axis, grip }
                            })
                        }
                        None if at.y < frame.lanes().min_y() && at.x >= frame.lanes().min_x() => {
                            self.scrub(at.x, &frame);
                            Some(Grab::Scrub)
                        }
                        None if frame.lanes().contains(at) => {
                            self.press(state, &frame, at, *modifiers, ctx)
                        }
                        None => None,
                    },
                    _ => None,
                };
                if let Some(grab) = grab {
                    state.grab = Some(grab);
                    ctx.capture_pointer();
                    ctx.keep_focus();
                    ctx.request_paint();
                }
            }
            Event::PointerMoved(position) => {
                let at = *position;
                let snap = self.grip_snap(state, &frame);
                if matches!(state.grab, Some(Grab::Grip { .. })) {
                    state.pointer = at;
                }
                match &mut state.grab {
                    Some(Grab::Grip { grip, from, moved }) => {
                        if !*moved && from.distance(at) < DRAG_SLOP {
                            return;
                        }
                        *moved = true;
                        if let Some(snap) = snap {
                            grip.drag(&frame, &self.arrangement, at, &snap);
                        }
                        ctx.request_paint();
                    }
                    Some(Grab::Scrub) => self.scrub(at.x, &frame),
                    Some(Grab::Pan(before)) => {
                        let (x, y) = (before.x - at.x, before.y - at.y);
                        *before = at;
                        self.timeline.scroll(x, 0.0);
                        self.board
                            .scroll_to(frame.top + y, self.arrangement.tracks().len());
                    }
                    Some(Grab::Slide { axis, grip }) => {
                        let scrollbar = self.scrollbar(&frame, *axis);
                        let reading = match axis {
                            ScrollAxis::Time => at.x,
                            ScrollAxis::Rows => at.y,
                        };
                        self.slide(*axis, scrollbar.at_for(reading - *grip));
                    }
                    None => self.light(state, &frame, Some(at), ctx),
                }
            }
            Event::PointerReleased { position, .. } => {
                self.release(state, &frame, ctx);
                self.light(state, &frame, Some(*position), ctx);
            }
            Event::PointerCancelled => {
                state.grab = None;
                ctx.request_paint();
            }
            Event::PointerExited => self.light(state, &frame, None, ctx),
            Event::KeyPressed {
                key: Key::ShiftLeft | Key::ShiftRight,
                ..
            } => {
                state.shift = true;
            }
            Event::KeyReleased {
                key: Key::ShiftLeft | Key::ShiftRight,
                ..
            } => {
                state.shift = false;
            }
            Event::KeyPressed {
                key: Key::Escape, ..
            } if state.grab.is_some() => {
                state.grab = None;
                ctx.release_pointer();
                ctx.request_paint();
                ctx.set_handled();
            }
            Event::Scroll {
                position,
                delta,
                modifiers,
                ..
            } => {
                if self.wheel(&frame, *position, *delta, *modifiers) {
                    ctx.set_handled();
                }
            }
            Event::DragMoved { position, offer } => {
                let spot = offer
                    .offers(URI_LIST)
                    .then(|| self.drop_spot(&frame, *position))
                    .flatten();
                if spot.is_some() {
                    ctx.accept_drag(Accept::copy(URI_LIST));
                    ctx.set_handled();
                }
                if state.dropping != spot {
                    state.dropping = spot;
                    ctx.request_paint();
                }
            }
            Event::DragLeft => {
                if state.dropping.take().is_some() {
                    ctx.request_paint();
                }
            }
            Event::DragDropped {
                position, offer, ..
            } => {
                state.dropping = None;
                ctx.request_paint();
                let Some(spot) = self.drop_spot(&frame, *position) else {
                    return;
                };
                if !offer.offers(URI_LIST) {
                    return;
                }
                ctx.set_handled();
                ctx.call(
                    &self
                        .reach
                        .act_with_pair(|editing, offer: DragOffer, spot: (TrackId, f64)| {
                            editing.drop_sounds(offer, Some(spot));
                        }),
                    (offer.clone(), spot),
                );
            }
            _ => {}
        }
    }

    fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.arrangement, &other.arrangement)
            && self.chosen == other.chosen
            && self.timeline == other.timeline
            && self.transport == other.transport
            && self.board == other.board
            && self.pastes == other.pastes
    }

    fn cursor(&self, state: &LanesState, bounds: Rect, point: Point) -> Option<CursorShape> {
        let frame = self.frame(bounds);
        let target = match &state.grab {
            Some(Grab::Grip { .. }) => return Some(CursorShape::Grabbing),
            Some(_) => return None,
            None => hit(&frame, &self.arrangement, point),
        };
        match target {
            Target::Clip {
                part: ClipPart::Edge(_),
                ..
            } => Some(CursorShape::ResizeColumn),
            Target::Clip {
                part: ClipPart::Fade(_),
                ..
            }
            | Target::VolumeKey { .. } => Some(CursorShape::Pointer),
            Target::Volume { .. } => Some(CursorShape::ResizeRow),
            Target::Clip {
                part: ClipPart::Body,
                ..
            } => Some(CursorShape::Grab),
            Target::Lane { .. } | Target::Empty => None,
        }
    }

    fn behavior(&self, _state: &LanesState) -> Behavior {
        Behavior::TRACKS_PLACE | Behavior::TRACKS_HOVER | Behavior::CATCHES_DROPS
    }

    fn debug_name(&self) -> &'static str {
        "SoundLanes"
    }
}

impl std::fmt::Debug for Lanes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Lanes")
            .field("tracks", &self.arrangement.tracks().len())
            .finish_non_exhaustive()
    }
}
