use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use rikka_animation::Channel;
use rikka_ui::motion;
use rustc_hash::FxHashMap;

use crate::lists::collection::cells::Cells;
use crate::lists::collection::spans::Spans;

const SETTLED: f32 = 0.25;

const STILL: f32 = 8.0;

const LONGEST: Duration = Duration::from_secs(2);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DriftState {
    pub(crate) drift: f32,
    pub(crate) until: f32,
}

impl DriftState {
    pub(crate) const AT_REST: DriftState = DriftState {
        drift: 0.0,
        until: f32::INFINITY,
    };

    pub(crate) fn foot(&self, top: f32, extent: f32) -> f32 {
        (top + self.drift + extent).min(top + self.until)
    }

    pub(crate) fn is_at_rest(&self) -> bool {
        self.drift.abs() < SETTLED
    }

    pub(crate) fn is_whole_at_rest(&self, extent: f32) -> bool {
        self.is_at_rest() && self.until >= extent
    }
}

#[derive(Default)]
struct Riding {
    shown: RefCell<FxHashMap<u64, DriftState>>,
    pressed: Cell<Option<u64>>,
}

#[derive(Clone, Default)]
pub(crate) struct Riders(Rc<Riding>);

impl Riders {
    pub(crate) fn shown(&self, id: u64) -> Option<DriftState> {
        self.0.shown.borrow().get(&id).copied()
    }

    pub(crate) fn clear(&self) {
        self.0.shown.borrow_mut().clear();
    }

    pub(crate) fn is(&self, other: &Riders) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    pub(crate) fn press(&self, id: u64) {
        self.0.pressed.set(Some(id));
    }

    pub(crate) fn forget_press(&self) {
        self.0.pressed.set(None);
    }

    pub(crate) fn is_pressed(&self, id: u64) -> bool {
        self.0.pressed.get() == Some(id)
    }

    pub(crate) fn take_pressed(&self) -> Option<u64> {
        self.0.pressed.take()
    }

    pub(crate) fn ride(
        &self,
        ride: &mut Ride,
        now: Instant,
        spans: &Spans,
        offset: f32,
        hole: Option<u64>,
    ) -> bool {
        let mut shown = self.0.shown.borrow_mut();
        shown.clear();
        ride.hole = hole;
        ride.frame(now, spans, offset, &mut shown)
    }
}

impl std::fmt::Debug for Riders {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Riders")
            .field("shown", &self.0.shown.borrow().len())
            .field("pressed", &self.0.pressed.get())
            .finish()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Order {
    slot: usize,
    step: usize,
}

impl Order {
    pub(crate) fn row(band: usize) -> Order {
        Order {
            slot: band + 1,
            step: 0,
        }
    }

    pub(crate) fn leaving(before: usize, step: usize) -> Order {
        Order {
            slot: before,
            step: step + 1,
        }
    }

    pub(crate) fn band(self) -> Option<usize> {
        match self.step {
            0 => self.slot.checked_sub(1),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rest {
    Band(usize),
    Below {
        anchor: Option<usize>,
        by: f32,
        extent: f32,
    },
    OutOfView {
        top: f32,
        extent: f32,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Leg {
    pub(crate) rest: Rest,
    pub(crate) order: Order,
    pub(crate) amplitude: f32,
    pub(crate) velocity: f32,
    since: Duration,
}

impl Leg {
    pub(crate) fn new(rest: Rest, order: Order, amplitude: f32, velocity: f32) -> Leg {
        Leg {
            rest,
            order,
            amplitude,
            velocity,
            since: Duration::ZERO,
        }
    }

    pub(crate) fn band(band: usize, amplitude: f32, velocity: f32) -> Leg {
        Leg::new(Rest::Band(band), Order::row(band), amplitude, velocity)
    }

    pub(crate) fn rests(&self) -> bool {
        rests(self.amplitude, self.velocity)
    }

    fn swing(&self, elapsed: Duration) -> (f32, f32) {
        let mut channel = Channel::new(self.amplitude);
        channel.velocity = self.velocity;
        channel.advance(motion::GLIDE, 0.0, elapsed.saturating_sub(self.since));
        (channel.value, channel.velocity)
    }

    fn top(&self, spans: &Spans) -> f32 {
        match self.rest {
            Rest::Band(band) => spans.top(band),
            Rest::Below { anchor, by, .. } => anchor.map_or(0.0, |band| spans.top(band + 1)) + by,
            Rest::OutOfView { top, .. } => top,
        }
    }

    fn extent(&self, spans: &Spans) -> f32 {
        match self.rest {
            Rest::Band(band) => spans.height(band),
            Rest::Below { extent, .. } | Rest::OutOfView { extent, .. } => extent,
        }
    }
}

fn rests(offset: f32, velocity: f32) -> bool {
    offset.abs() < SETTLED && velocity.abs() < STILL
}

#[derive(Clone, Debug)]
pub(crate) struct Ghost {
    pub(crate) id: u64,
    pub(crate) name: u64,
    pub(crate) index: usize,
    pub(crate) cells: Option<Cells>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Shown {
    pub(crate) id: u64,
    pub(crate) order: Order,
    pub(crate) top: f32,
    pub(crate) extent: f32,
    pub(crate) state: DriftState,
    pub(crate) velocity: f32,
    rests: bool,
}

impl Shown {
    fn head(&self) -> f32 {
        self.top + self.state.drift
    }

    fn foot(&self) -> f32 {
        self.state.foot(self.top, self.extent)
    }

    fn is_exposed(&self) -> bool {
        self.foot() > self.head()
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moving {
    pub(crate) top: f32,
    pub(crate) velocity: f32,
}

struct Pose {
    drift: f32,
    velocity: f32,
    rests: bool,
}

#[derive(Clone, Copy, Debug)]
struct Painted {
    at: Instant,
    offset: f32,
}

#[derive(Debug)]
pub(crate) struct Ride {
    started: Option<Instant>,
    painted: Option<Painted>,
    offset: f32,
    legs: FxHashMap<u64, Leg>,
    sequence: Vec<u64>,
    end: Leg,
    hole: Option<u64>,
    pub(crate) ghosts: Vec<Ghost>,
}

impl Ride {
    pub(crate) fn new(
        legs: FxHashMap<u64, Leg>,
        ghosts: Vec<Ghost>,
        end: Leg,
        hole: Option<u64>,
        offset: f32,
        started: Option<Instant>,
    ) -> Ride {
        let mut ride = Ride {
            started,
            painted: None,
            offset,
            legs,
            sequence: Vec::new(),
            end,
            hole,
            ghosts,
        };
        ride.arrange();
        ride
    }

    fn arrange(&mut self) {
        let legs = &self.legs;
        self.sequence.clear();
        self.sequence.extend(legs.keys().copied());
        self.sequence
            .sort_unstable_by_key(|id| (legs[id].order, *id));
    }

    pub(crate) fn admit(&mut self, window: Range<usize>, names: &[u64], spans: &Spans) {
        let mut beside: Option<&Leg> = None;
        let mut late: Vec<(usize, u64, Option<Leg>)> = Vec::new();
        for (band, name) in window.zip(names) {
            match self.legs.get(name) {
                Some(leg) if matches!(leg.rest, Rest::Band(_)) => beside = Some(leg),
                _ => late.push((band, *name, beside.copied())),
            }
        }
        if late.is_empty() {
            return;
        }
        let first = self
            .sequence
            .iter()
            .map(|id| self.legs[id])
            .find(|leg| matches!(leg.rest, Rest::Band(_)));
        let (elapsed, offset) = self.last_painted();
        let shown: Vec<Shown> = self.last_rows(spans).collect();
        for (band, name, beside) in late {
            let rest = spans.top(band);
            let Moving { top, velocity } = match self.legs.get(&name) {
                Some(leaving) => self.moving(leaving, elapsed, offset, spans),
                None => {
                    let (drift, velocity) = beside
                        .or(first)
                        .map_or((0.0, 0.0), |leg| leg.swing(elapsed));
                    let seen_above = shown
                        .iter()
                        .filter(|row| row.order < Order::row(band) && row.is_exposed())
                        .map(Shown::foot)
                        .fold(f32::NEG_INFINITY, f32::max);
                    Moving {
                        top: (rest + drift).max(seen_above),
                        velocity,
                    }
                }
            };
            let leg = Leg {
                since: elapsed,
                ..Leg::band(band, top - rest, velocity)
            };
            self.legs.insert(name, leg);
            self.ghosts.retain(|ghost| ghost.id != name);
        }
        self.arrange();
    }

    fn last_painted(&self) -> (Duration, f32) {
        match self.painted {
            Some(Painted { at, offset }) => (self.elapsed(at), offset),
            None => (Duration::ZERO, self.offset),
        }
    }

    pub(crate) fn seat(&self, ghost: &Ghost, spans: &Spans) -> Option<(f32, f32)> {
        let leg = self.legs.get(&ghost.id)?;
        Some((leg.top(spans), leg.extent(spans)))
    }

    pub(crate) fn band_at(&self, along: f32, gap: f32, spans: &Spans) -> Option<usize> {
        self.last_rows(spans)
            .find(|row| {
                let foot = row.state.foot(row.top, row.extent - gap);
                (row.head()..foot).contains(&along)
            })
            .and_then(|row| row.order.band())
    }

    pub(crate) fn drawn_top(&self, band: usize, spans: &Spans) -> Option<f32> {
        self.last_rows(spans)
            .find(|row| row.order == Order::row(band))
            .map(|row| row.head())
    }

    pub(crate) fn clock(&self) -> Option<Instant> {
        self.painted.map(|painted| painted.at).or(self.started)
    }

    pub(crate) fn last_rows<'a>(&'a self, spans: &'a Spans) -> impl Iterator<Item = Shown> + 'a {
        let (elapsed, offset) = self.last_painted();
        self.rows(elapsed, offset, spans)
    }

    pub(crate) fn last_end(&self, spans: &Spans) -> Moving {
        let (elapsed, offset) = self.last_painted();
        self.moving(&self.end, elapsed, offset, spans)
    }

    fn elapsed(&self, at: Instant) -> Duration {
        self.started.map_or(Duration::ZERO, |started| {
            at.saturating_duration_since(started)
        })
    }

    fn frame(
        &mut self,
        now: Instant,
        spans: &Spans,
        offset: f32,
        shown: &mut FxHashMap<u64, DriftState>,
    ) -> bool {
        self.started.get_or_insert(now);
        self.painted = Some(Painted { at: now, offset });
        let elapsed = self.elapsed(now);
        let mut resting = self.pose(&self.end, elapsed, offset).rests;
        for row in self.rows(elapsed, offset, spans) {
            resting &= row.rests;
            shown.insert(row.id, row.state);
        }
        if resting || elapsed >= LONGEST {
            shown.clear();
            return false;
        }
        true
    }

    fn moving(&self, leg: &Leg, elapsed: Duration, offset: f32, spans: &Spans) -> Moving {
        let Pose {
            drift, velocity, ..
        } = self.pose(leg, elapsed, offset);
        Moving {
            top: leg.top(spans) + drift,
            velocity,
        }
    }

    fn pose(&self, leg: &Leg, elapsed: Duration, offset: f32) -> Pose {
        let (swing, velocity) = leg.swing(elapsed);
        let scrolled = match leg.rest {
            Rest::OutOfView { .. } => offset - self.offset,
            Rest::Band(_) | Rest::Below { .. } => 0.0,
        };
        Pose {
            drift: swing + scrolled,
            velocity,
            rests: rests(swing, velocity),
        }
    }

    fn rows<'a>(
        &'a self,
        elapsed: Duration,
        offset: f32,
        spans: &'a Spans,
    ) -> impl Iterator<Item = Shown> + 'a {
        let mut covered_from = self.moving(&self.end, elapsed, offset, spans).top;
        self.sequence.iter().rev().map(move |id| {
            let leg = &self.legs[id];
            let top = leg.top(spans);
            if self.hole == Some(*id) {
                return Shown {
                    id: *id,
                    order: leg.order,
                    top,
                    extent: leg.extent(spans),
                    state: DriftState::AT_REST,
                    velocity: 0.0,
                    rests: true,
                };
            }
            let Pose {
                drift,
                velocity,
                rests,
            } = self.pose(leg, elapsed, offset);
            let until = covered_from - top;
            covered_from = covered_from.min(top + drift);
            Shown {
                id: *id,
                order: leg.order,
                top,
                extent: leg.extent(spans),
                state: DriftState { drift, until },
                velocity,
                rests,
            }
        })
    }
}
