use std::time::Instant;

use rikka_types::{Gesture, GesturePhase, Point, PointerButton, Rect, ScrollDelta, Size};

use crate::input::{Event, EventCtx, ScrollPhase, ScrollSource, Velocity};
use crate::motion;
use crate::paint::{PaintCtx, Quad};
use crate::scroll::place::{Place, ScrollPosition};
use crate::style::Axis;

pub const WIDTH: f32 = 6.0;
const MARGIN: f32 = 2.0;
const MIN_THUMB: f32 = 24.0;

const IDLE_WIDTH: f32 = 0.55;

const IDLE_ALPHA: f32 = 0.2;
const HOVER_ALPHA: f32 = 0.35;
const HELD_ALPHA: f32 = 0.5;

pub const FLOOR: f32 = 1.0;
pub const APPROACH_ROOMS: f32 = 1.5;
const STRAYED: f32 = 1.0;
const RETURNED: f32 = 0.5;

const COAST_FLOOR: f32 = 60.0;
const COAST_CEILING: f32 = 8000.0;
const COAST_REST: f32 = 0.25;

pub const LANE: f32 = WIDTH + MARGIN * 2.0;

fn band(axis: Axis, bounds: Rect, start: f32, extent: f32, thickness: f32) -> Rect {
    match axis {
        Axis::Vertical => Rect::new(bounds.max_x() - WIDTH - MARGIN, start, thickness, extent),
        Axis::Horizontal => Rect::new(start, bounds.max_y() - WIDTH - MARGIN, extent, thickness),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lanes {
    pub down: bool,
    pub across: bool,
}

impl Lanes {
    pub fn needed(room: Rect, content: Size) -> Self {
        Self {
            down: furthest(room.height(), content.height) > 0.0,
            across: furthest(room.width(), content.width) > 0.0,
        }
    }

    pub fn room(self, bounds: Rect, reserved: Size) -> Rect {
        Rect::new(
            bounds.x(),
            bounds.y(),
            (bounds.width() - if self.down { lane(reserved.width) } else { 0.0 }).max(0.0),
            (bounds.height()
                - if self.across {
                    lane(reserved.height)
                } else {
                    0.0
                })
            .max(0.0),
        )
    }
}

pub fn lane(reserved: f32) -> f32 {
    (LANE - reserved).max(0.0)
}

pub fn track(axis: Axis, bounds: Rect, room: Rect) -> Rect {
    match axis {
        Axis::Vertical => Rect::new(bounds.x(), room.y(), bounds.width(), room.height()),
        Axis::Horizontal => Rect::new(room.x(), bounds.y(), room.width(), bounds.height()),
    }
}

pub fn max_scroll(axis: Axis, bounds: Rect, content: f32) -> f32 {
    furthest(axis.room(bounds), content)
}

pub fn furthest(room: f32, content: f32) -> f32 {
    let overflow = content - room;
    if overflow < FLOOR { 0.0 } else { overflow }
}

pub fn at_end(target: f32, furthest: f32) -> bool {
    target >= furthest - FLOOR
}

pub fn away(was: bool, target: f32, furthest: f32, room: f32) -> bool {
    let behind = furthest - target;
    match was {
        true => behind > room * RETURNED,
        false => behind > room * STRAYED,
    }
}

pub fn travel(axis: Axis, delta: ScrollDelta, source: ScrollSource) -> f32 {
    let along = axis.coord(delta.offset());
    let across = axis.across().coord(delta.offset());
    match () {
        _ if along.abs() >= across.abs() => along,
        _ if axis == Axis::Horizontal && source == ScrollSource::Wheel => across,
        _ => 0.0,
    }
}

pub fn bar(axis: Axis, bounds: Rect, content: f32, offset: f32) -> Option<(Rect, Rect)> {
    let furthest = max_scroll(axis, bounds, content);
    if furthest <= 0.0 {
        return None;
    }
    let room = axis.room(bounds);
    let start = axis.coord(bounds.origin) + MARGIN;
    let track = band(axis, bounds, start, room - MARGIN * 2.0, WIDTH);
    let thumb_extent = (axis.room(track) * (room / content)).max(MIN_THUMB);
    let travelled = (offset / furthest).clamp(0.0, 1.0);
    let thumb = band(
        axis,
        bounds,
        start + travelled * (axis.room(track) - thumb_extent),
        thumb_extent,
        WIDTH,
    );
    Some((track, thumb))
}

pub fn dragged_to(
    axis: Axis,
    bounds: Rect,
    content: f32,
    offset: f32,
    grab: f32,
    pointer: Point,
) -> Option<f32> {
    let (track, thumb) = bar(axis, bounds, content, offset)?;
    let travel = (axis.room(track) - axis.room(thumb)).max(f32::EPSILON);
    let reached = axis.coord(pointer) - grab - axis.coord(track.origin);
    Some((reached / travel).clamp(0.0, 1.0) * max_scroll(axis, bounds, content))
}

pub fn reveal(offset: f32, start: f32, extent: f32, room: f32) -> f32 {
    let end = start + extent - room;
    offset.clamp(start.min(end).max(0.0), start.max(end).max(0.0))
}

pub fn follow(offset: f32, start: f32, extent: f32, room: f32, furthest: f32) -> f32 {
    reveal(offset, start, extent, room).clamp(0.0, furthest)
}

fn reach(axis: Axis, bounds: Rect) -> Rect {
    match axis {
        Axis::Vertical => Rect::new(bounds.max_x() - LANE, bounds.y(), LANE, bounds.height()),
        Axis::Horizontal => Rect::new(bounds.x(), bounds.max_y() - LANE, bounds.width(), LANE),
    }
}

pub fn grab(axis: Axis, bounds: Rect, content: f32, offset: f32, at: Point) -> Option<f32> {
    let (_, thumb) = bar(axis, bounds, content, offset)?;
    if !reach(axis, bounds).contains(at) {
        return None;
    }
    let along = axis.coord(at) - axis.coord(thumb.origin);
    match (0.0..=axis.room(thumb)).contains(&along) {
        true => Some(along),
        false => Some(axis.room(thumb) / 2.0),
    }
}

#[derive(Debug)]
pub enum Grabbed {
    Missed,
    Moved(f32),
    Rested,
}

#[derive(Debug, Default)]
pub struct Grip {
    grab: Option<f32>,
}

impl Grip {
    pub fn is_dragging(&self) -> bool {
        self.grab.is_some()
    }

    pub fn handle_event(
        &mut self,
        axis: Axis,
        track: Rect,
        content: f32,
        offset: f32,
        event: &Event,
        ctx: &mut EventCtx<'_>,
    ) -> Grabbed {
        let taken = match *event {
            Event::PointerPressed {
                button: PointerButton::Primary,
                position,
                ..
            } if self.grab.is_none() => {
                let Some(grab) = grab(axis, track, content, offset, position) else {
                    return Grabbed::Missed;
                };
                self.grab = Some(grab);
                ctx.capture_pointer();
                Some(position)
            }
            Event::PointerMoved(position) if self.grab.is_some() => Some(position),
            Event::PointerReleased { .. } if self.grab.is_some() => {
                self.grab = None;
                ctx.release_pointer();
                None
            }
            _ => return Grabbed::Missed,
        };

        ctx.request_paint();
        ctx.set_handled();
        let reached = taken.and_then(|position| {
            dragged_to(
                axis,
                track,
                content,
                offset,
                self.grab.unwrap_or_default(),
                position,
            )
        });
        match reached {
            Some(to) => Grabbed::Moved(to),
            None => Grabbed::Rested,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Drive {
    #[default]
    Eased,
    Held,
    Lifted,
    Coasting,
}

#[derive(Debug, Default)]
pub struct Scroll {
    target: f32,
    rendered: f32,
    drawn: f32,
    shifted: f32,
    impulse: f32,
    jumped: bool,
    aiming: bool,
    mirrored: ScrollPosition,
    drive: Drive,
    hand: Velocity,
    launch: Option<f32>,
}

impl Scroll {
    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn rendered(&self) -> f32 {
        self.rendered
    }

    /// The offset of the last frame, in the coordinates the content has now: unlike
    /// [`rendered`](Scroll::rendered) it ignores input that no frame has shown yet.
    pub fn drawn(&self) -> f32 {
        self.drawn
    }

    pub fn ready_for(&self) -> f32 {
        match self.drive {
            Drive::Coasting => self.rendered,
            Drive::Eased | Drive::Held | Drive::Lifted => self.target,
        }
    }

    pub fn is_coasting(&self) -> bool {
        matches!(self.drive, Drive::Lifted | Drive::Coasting)
    }

    pub(crate) fn is_lifted(&self) -> bool {
        self.drive == Drive::Lifted
    }

    pub fn aim(&mut self, offset: f32) {
        if offset != self.target {
            self.impulse = 0.0;
            self.aiming = true;
            self.ease();
        }
        self.target = offset;
    }

    pub(crate) fn leap_within(&mut self, offset: f32, room: f32) {
        let near = self.rendered.clamp(offset - room, offset + room);
        if near != self.rendered {
            self.snap(near);
        }
    }

    pub fn snap(&mut self, offset: f32) {
        self.target = offset;
        self.rendered = offset;
        self.shifted = 0.0;
        self.impulse = 0.0;
        self.jumped = true;
        self.aiming = false;
        self.ease();
    }

    fn ease(&mut self) {
        self.drive = Drive::Eased;
        self.hand.clear();
        self.launch = None;
    }

    pub fn interrupt(&mut self) {
        let gliding = std::mem::take(&mut self.aiming) || self.drive != Drive::Eased;
        if gliding && self.target != self.rendered {
            self.snap(self.rendered);
        }
        self.ease();
    }

    fn halt(&mut self) -> bool {
        if !self.is_coasting() {
            return false;
        }
        self.snap(self.rendered);
        true
    }

    pub fn halts_on(&mut self, event: &Event) -> bool {
        let halting = match event {
            Event::PointerPressed { .. } => true,
            Event::Gesture { gesture, .. } => matches!(
                gesture,
                Gesture::Hold {
                    phase: GesturePhase::Began,
                    ..
                }
            ),
            _ => false,
        };
        halting && self.halt()
    }

    pub fn scrolled(&mut self, travel: f32, source: ScrollSource, furthest: f32) -> bool {
        self.seize(travel, source);
        let moved = match source {
            ScrollSource::Wheel => self.nudge(travel, furthest),
            ScrollSource::Continuous(_) => self.drag(travel, furthest),
        };
        let lifted = source == ScrollSource::Continuous(ScrollPhase::Ended)
            && self.drive == Drive::Held
            && furthest > 0.0;
        if lifted {
            self.drive = Drive::Lifted;
        }
        moved || lifted
    }

    pub(crate) fn seize(&mut self, travel: f32, source: ScrollSource) {
        if travel == 0.0 {
            return;
        }
        match source {
            ScrollSource::Wheel => self.interrupt(),
            ScrollSource::Continuous(_) if self.drive != Drive::Held => {
                self.snap(self.rendered);
                self.drive = Drive::Held;
            }
            ScrollSource::Continuous(_) => {}
        }
    }

    fn drag(&mut self, travel: f32, furthest: f32) -> bool {
        if self.drive != Drive::Held {
            return false;
        }
        let from = self.target.clamp(0.0, furthest);
        let next = (self.target + travel).clamp(0.0, furthest);
        self.target = next;
        self.rendered = next;
        self.jumped = true;
        next != from
    }

    fn coast(&mut self, now: Instant, furthest: f32) {
        let speed = self.hand.at(now).clamp(-COAST_CEILING, COAST_CEILING);
        if speed.abs() < COAST_FLOOR {
            self.ease();
            return;
        }
        self.target = (self.rendered + motion::COAST.launch_distance(speed)).clamp(0.0, furthest);
        self.hand.clear();
        self.launch = Some(speed);
        self.drive = Drive::Coasting;
    }

    pub fn adopt(&mut self, place: Option<&Place>, subject: Option<u64>) -> Option<ScrollPosition> {
        let stand = place?.get();
        if stand == self.mirrored || stand.subject != subject {
            return None;
        }
        self.mirrored = stand;
        self.snap(stand.offset);
        Some(stand)
    }

    pub fn heed(&mut self, place: Option<&Place>, furthest: f32, room: f32) -> bool {
        if !place.is_some_and(Place::take_end) {
            return false;
        }
        self.leap_within(furthest, room);
        self.aim(furthest);
        true
    }

    pub fn stand(&self, furthest: f32, room: f32) -> ScrollPosition {
        let standing = self.ready_for();
        ScrollPosition {
            subject: None,
            offset: standing,
            ended: at_end(standing, furthest),
            away: away(self.mirrored.away, standing, furthest, room),
            row: None,
        }
    }

    pub fn publish(&mut self, place: Option<&Place>, stand: ScrollPosition) {
        let Some(place) = place else {
            return;
        };
        self.mirrored = stand;
        place.record(stand);
    }

    pub fn shift(&mut self, delta: f32) {
        self.target += delta;
        self.rendered += delta;
        self.drawn += delta;
        self.shifted += delta;
        self.hand.shift(delta);
    }

    pub fn nudge(&mut self, travel: f32, furthest: f32) -> bool {
        if travel != 0.0 && self.drive != Drive::Eased {
            self.interrupt();
        }
        let from = self.target.clamp(0.0, furthest);
        let next = (self.target + travel).clamp(0.0, furthest);
        self.impulse += next - from;
        self.target = next;
        self.aiming = false;
        next != from
    }

    fn stop_at_edges(&mut self, furthest: f32) {
        let within = self.rendered.clamp(0.0, furthest);
        self.jumped |= within != self.rendered;
        self.rendered = within;
    }

    pub fn advance(&mut self, ctx: &mut PaintCtx<'_>, axis: Axis, furthest: f32) -> f32 {
        let key = ("scroll", lane_name(axis));
        self.target = self.target.clamp(0.0, furthest);
        self.stop_at_edges(furthest);
        if matches!(self.drive, Drive::Held | Drive::Lifted) {
            self.hand.add(ctx.now(), self.target);
        }
        if self.drive == Drive::Lifted {
            self.coast(ctx.now(), furthest);
        }
        let shifted = std::mem::take(&mut self.shifted);
        match std::mem::take(&mut self.jumped) {
            true => ctx.jump(key, self.rendered),
            false => ctx.shift(key, shifted),
        }
        if let Some(speed) = self.launch.take() {
            ctx.fling(key, self.rendered, speed);
        }
        let impulse = std::mem::take(&mut self.impulse);
        if impulse != 0.0 {
            ctx.impel(key, motion::SCROLL.launch_speed(impulse));
        }
        let curve = match self.drive {
            Drive::Coasting => motion::COAST,
            Drive::Eased | Drive::Held | Drive::Lifted => motion::SCROLL,
        };
        self.rendered = ctx.animate_curve(key, self.target, curve);
        self.stop_at_edges(furthest);
        if std::mem::take(&mut self.jumped) {
            ctx.jump(key, self.rendered);
        }
        if self.drive == Drive::Coasting && (self.target - self.rendered).abs() < COAST_REST {
            self.rendered = self.target;
            ctx.jump(key, self.target);
            self.ease();
        }
        self.drawn = self.rendered;
        self.rendered
    }
}

fn lane_name(axis: Axis) -> &'static str {
    match axis {
        Axis::Vertical => "down",
        Axis::Horizontal => "across",
    }
}

pub fn paint_thumb(
    ctx: &mut PaintCtx<'_>,
    axis: Axis,
    bounds: Rect,
    content: f32,
    offset: f32,
    (attentive, pressed): (bool, bool),
) {
    let Some((_, thumb)) = bar(axis, bounds, content, offset) else {
        return;
    };
    let alpha = match () {
        _ if pressed => HELD_ALPHA,
        _ if attentive => HOVER_ALPHA,
        _ => IDLE_ALPHA,
    };
    let target = ctx.theme().palette().overlay.with_alpha(alpha);
    let lane = lane_name(axis);
    let fill = ctx.animate_curve(("scrollbar", lane, "color"), target, motion::HOVER);
    let width = ctx.animate_curve(
        ("scrollbar", lane, "width"),
        if pressed || attentive {
            WIDTH
        } else {
            WIDTH * IDLE_WIDTH
        },
        motion::MORPH,
    );
    let thickness = match axis {
        Axis::Vertical => Size::new(width, thumb.height()),
        Axis::Horizontal => Size::new(thumb.width(), width),
    };
    ctx.draw_quad(
        Quad::new(Rect::from_center(thumb.center(), thickness))
            .fill(fill)
            .radius(width / 2.0),
    );
}
