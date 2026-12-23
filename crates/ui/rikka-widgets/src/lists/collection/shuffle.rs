use std::ops::Range;
use std::time::Instant;

use rikka_ui::hash_of;
use rustc_hash::FxHashMap;

use crate::lists::collection::ride::{DriftState, Ghost, Leg, Moving, Order, Rest, Ride};
use crate::lists::collection::spans::{Moved, Spans};
use crate::lists::collection::{CollectionState, Gravity, Kept, NUDGE};

const LEFT: &str = "left";

const MOMENTUM_REACH: f32 = 0.25;

pub(crate) struct Change<'a> {
    pub(crate) bands: usize,
    pub(crate) name: &'a dyn Fn(usize) -> u64,
    pub(crate) held: Option<u64>,
    pub(crate) focused: Option<usize>,
    pub(crate) follow: bool,
    pub(crate) gravity: Gravity,
}

#[derive(Clone, Copy, Debug)]
struct Pair {
    was: usize,
    now: usize,
    steady: bool,
}

struct Shifted {
    moved: isize,
    first: Pair,
    shown: f32,
}

#[derive(Clone, Copy, Debug)]
enum Anchor {
    Top,
    Row(Pair),
    Loose,
}

#[derive(Clone, Copy, Debug)]
struct Resting {
    band: usize,
    top: f32,
}

#[derive(Clone, Debug)]
struct Drawn {
    ghost: Ghost,
    order: Order,
    resting: Option<Resting>,
    top: f32,
    extent: f32,
    foot: f32,
    velocity: f32,
}

impl Drawn {
    fn is_seen(&self, room: f32) -> bool {
        visible(self.top, self.foot, room) > NUDGE
    }

    fn is_within(&self, room: f32, margin: f32) -> bool {
        self.top + self.extent > NUDGE - margin && self.top < room + margin - NUDGE
    }

    fn is_in_flight(&self) -> bool {
        self.resting
            .is_none_or(|resting| (resting.top - self.top).abs() > NUDGE)
    }

    fn resting_view(&self, room: f32) -> f32 {
        self.resting.map_or(0.0, |resting| {
            visible(resting.top, resting.top + self.extent, room)
        })
    }
}

#[derive(Debug)]
pub(crate) struct Shuffle {
    pairs: Vec<Pair>,
    drawn: Vec<Drawn>,
    end: Moving,
    window: Range<usize>,
    count: usize,
    edges: Option<(u64, u64)>,
    offset: f32,
    anchor: Anchor,
    held: Option<u64>,
    generation: u64,
    since: Option<Instant>,
}

pub(crate) struct Stage<'a> {
    pub(crate) spans: &'a Spans,
    pub(crate) offset: f32,
    pub(crate) room: f32,
    pub(crate) window: Range<usize>,
    pub(crate) hole: Option<u64>,
}

impl Stage<'_> {
    fn top(&self, band: usize) -> f32 {
        self.spans.top(band) - self.offset
    }

    fn holds(&self, band: usize) -> bool {
        match band == self.spans.count() {
            true => self.window.end == band,
            false => self.window.contains(&band),
        }
    }
}

fn visible(from: f32, to: f32, room: f32) -> f32 {
    (to.min(room) - from.max(0.0)).max(0.0)
}

fn matched(
    drawn: &[Drawn],
    reach: usize,
    before: usize,
    after: usize,
    name: &dyn Fn(usize) -> u64,
    held: Option<u64>,
) -> Vec<Pair> {
    let mut seats: FxHashMap<u64, usize> = FxHashMap::default();
    let (rows, ghosts): (Vec<usize>, Vec<usize>) =
        (0..drawn.len()).partition(|at| drawn[*at].resting.is_some());
    for at in rows.into_iter().chain(ghosts) {
        seats.entry(drawn[at].ghost.name).or_insert(at);
    }
    let mut pairs = Vec::with_capacity(seats.len());
    for now in searched(drawn, reach, before, after).into_iter().flatten() {
        if seats.is_empty() {
            break;
        }
        if let Some(was) = seats.remove(&name(now)) {
            pairs.push(Pair {
                was,
                now,
                steady: false,
            });
        }
    }
    pairs.sort_unstable_by_key(|pair| pair.was);
    let held = held.and_then(|held| {
        pairs
            .iter()
            .position(|pair| drawn[pair.was].ghost.name == held)
    });
    steady(&mut pairs, held);
    pairs
}

fn searched(drawn: &[Drawn], reach: usize, before: usize, after: usize) -> Vec<Range<usize>> {
    let up = reach + before.saturating_sub(after);
    let down = reach + after.saturating_sub(before);
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for band in drawn.iter().filter_map(|row| row.order.band()) {
        let around = band.saturating_sub(up)..(band + 1 + down).min(after);
        match ranges.last_mut() {
            Some(last) if around.start <= last.end => last.end = last.end.max(around.end),
            _ => ranges.push(around),
        }
    }
    ranges
}

fn steady(pairs: &mut [Pair], held: Option<usize>) {
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; pairs.len()];
    for (at, pair) in pairs.iter().enumerate() {
        if held == Some(at) {
            continue;
        }
        let rank = tails.partition_point(|tail| pairs[*tail].now < pair.now);
        before[at] = rank.checked_sub(1).map(|rank| tails[rank]);
        match tails.get_mut(rank) {
            Some(tail) => *tail = at,
            None => tails.push(at),
        }
    }
    let mut walk = tails.last().copied();
    while let Some(at) = walk {
        pairs[at].steady = true;
        walk = before[at];
    }
    if let Some(at) = held {
        let held = pairs[at];
        let keeps_order = pairs
            .iter()
            .filter(|pair| pair.steady)
            .all(|pair| (pair.was < held.was) == (pair.now < held.now));
        pairs[at].steady = keeps_order;
    }
}

impl CollectionState {
    pub(crate) fn reshuffle(&mut self, change: &Change<'_>) -> Option<Shuffle> {
        let window = self.window.clone();
        let count = self.spans.count();
        let ride = self.ride.take();
        if window.is_empty() || window.end > count || self.names.len() != window.len() {
            return None;
        }
        let since = ride.as_ref().and_then(Ride::clock);
        let (drawn, end) = self.picture(ride, change.held);
        let pairs = matched(
            &drawn,
            window.len(),
            count,
            change.bands,
            change.name,
            change.held,
        );

        let moved = |pair: &Pair| {
            let was = drawn[pair.was].resting?.band;
            Some(Moved { was, now: pair.now })
        };
        let mut kept = pairs.iter().filter(|pair| pair.steady).filter_map(moved);
        let first = kept.next();
        let ends = first.map(|first| (first, kept.next_back().unwrap_or(first)));
        self.spans
            .remap(change.bands, &window, ends, pairs.iter().filter_map(moved));
        if self.across == 1
            && let Some(hovered) = &mut self.hovered
            && let Some(row) = pairs
                .iter()
                .filter_map(moved)
                .find(|row| row.was == hovered.index)
        {
            hovered.index = row.now;
        }
        self.window = match ends {
            Some((first, last)) => first.now..last.now + 1,
            None => 0..0,
        };
        self.generation += 1;

        let mut shuffle = Shuffle {
            pairs,
            drawn,
            end,
            window,
            count,
            edges: self.edges,
            offset: self.viewing.scroll.rendered(),
            anchor: Anchor::Loose,
            held: change.held,
            generation: self.generation,
            since,
        };
        let pressed = self.riders.take_pressed();
        let caught = pressed.and_then(|name| shuffle.catch(name, self.room));
        shuffle.anchor = self.anchor_shuffled(&shuffle, change, pressed, caught);
        Some(shuffle)
    }

    fn picture(&self, ride: Option<Ride>, held: Option<u64>) -> (Vec<Drawn>, Moving) {
        let offset = self.viewing.scroll.rendered();
        let mut drawn: Vec<Drawn> = Vec::with_capacity(self.names.len());
        let mut riding: FxHashMap<u64, (DriftState, f32)> = FxHashMap::default();
        let mut end = Moving {
            top: self.spans.content() - offset,
            velocity: 0.0,
        };
        if let Some(mut ride) = ride {
            let mut ghosts: FxHashMap<u64, Ghost> = std::mem::take(&mut ride.ghosts)
                .into_iter()
                .map(|ghost| (ghost.id, ghost))
                .collect();
            let last = ride.last_end(&self.spans);
            end = Moving {
                top: last.top - offset,
                ..last
            };
            for row in ride.last_rows(&self.spans) {
                let Some(ghost) = ghosts.remove(&row.id) else {
                    riding.insert(row.id, (row.state, row.velocity));
                    continue;
                };
                if held == Some(ghost.name) {
                    continue;
                }
                let top = row.top - offset;
                drawn.push(Drawn {
                    ghost: Ghost {
                        cells: ghost.cells.or_else(|| self.previous.clone()),
                        ..ghost
                    },
                    order: row.order,
                    resting: None,
                    top: top + row.state.drift,
                    extent: row.extent,
                    foot: row.state.foot(top, row.extent),
                    velocity: row.velocity,
                });
            }
        }
        for (band, name) in self.window.clone().zip(&self.names) {
            let top = self.spans.top(band) - offset;
            let extent = self.spans.height(band);
            let (state, velocity) = riding
                .get(name)
                .copied()
                .unwrap_or((DriftState::AT_REST, 0.0));
            drawn.push(Drawn {
                ghost: Ghost {
                    id: *name,
                    name: *name,
                    index: band,
                    cells: self.previous.clone(),
                },
                order: Order::row(band),
                resting: Some(Resting { band, top }),
                top: top + state.drift,
                extent,
                foot: state.foot(top, extent),
                velocity,
            });
        }
        drawn.sort_by_key(|row| row.order);
        (drawn, end)
    }

    fn anchor_shuffled(
        &mut self,
        shuffle: &Shuffle,
        change: &Change<'_>,
        pressed: Option<u64>,
        caught: Option<Pair>,
    ) -> Anchor {
        let room = self.room;
        let offset = shuffle.offset;
        if room <= 0.0 {
            return Anchor::Loose;
        }
        let follows = change.follow && self.viewing.holds_end();
        let anchor = match caught {
            Some(pair) => Anchor::Row(pair),
            None if follows => shuffle.reading_row(room).map_or(Anchor::Loose, Anchor::Row),
            None if offset <= NUDGE && change.gravity == Gravity::Start => Anchor::Top,
            None => shuffle
                .held_row(pressed, change.focused, room)
                .or_else(|| shuffle.reading_row(room))
                .map_or(Anchor::Loose, Anchor::Row),
        };
        let standing = match anchor {
            Anchor::Top => 0.0,
            Anchor::Row(pair) => self.spans.top(pair.now) - shuffle.resting_top(pair),
            Anchor::Loose => offset,
        };
        let target = match change.follow {
            true => standing,
            false => standing.clamp(0.0, (self.spans.content() - room).max(0.0)),
        };
        let shift = target - offset;
        if shift != 0.0 {
            self.viewing.scroll.shift(shift);
            self.origin += shift;
        }
        self.kept = match anchor {
            Anchor::Loose => None,
            _ if follows => None,
            Anchor::Top => Some(Kept::Top),
            Anchor::Row(pair) => Some(Kept::Row {
                band: pair.now,
                screen: self.spans.top(pair.now) - target,
            }),
        };
        anchor
    }
}

impl Shuffle {
    fn catch(&mut self, name: u64, room: f32) -> Option<Pair> {
        let pair = self.pairs.iter().copied().find(|pair| {
            let row = &self.drawn[pair.was];
            pair.steady && row.ghost.name == name && row.is_in_flight() && row.is_seen(room)
        })?;
        self.drawn[pair.was].resting = None;
        for row in &mut self.drawn {
            row.velocity = 0.0;
        }
        self.end.velocity = 0.0;
        Some(pair)
    }

    fn resting_top(&self, pair: Pair) -> f32 {
        let row = &self.drawn[pair.was];
        row.resting.map_or(row.top, |resting| resting.top)
    }

    fn readable(&self, room: f32) -> impl Iterator<Item = (Pair, f32)> + '_ {
        self.pairs
            .iter()
            .filter(|pair| pair.steady)
            .map(move |pair| (*pair, self.drawn[pair.was].resting_view(room)))
            .filter(|(_, shown)| *shown > NUDGE)
    }

    fn held_row(&self, pressed: Option<u64>, focused: Option<usize>, room: f32) -> Option<Pair> {
        let rows = || self.readable(room).map(|(pair, _)| pair);
        pressed
            .and_then(|name| rows().find(|pair| self.drawn[pair.was].ghost.name == name))
            .or_else(|| focused.and_then(|index| rows().find(|pair| pair.now == index)))
    }

    fn reading_row(&self, room: f32) -> Option<Pair> {
        let mut groups: Vec<Shifted> = Vec::new();
        for (pair, shown) in self.readable(room) {
            let moved = pair.now as isize - self.drawn[pair.was].ghost.index as isize;
            match groups.iter_mut().find(|group| group.moved == moved) {
                Some(group) => group.shown += shown,
                None => groups.push(Shifted {
                    moved,
                    first: pair,
                    shown,
                }),
            }
        }
        groups
            .into_iter()
            .reduce(|most, group| match group.shown > most.shown {
                true => group,
                false => most,
            })
            .map(|group| group.first)
    }

    fn is_same_list(&self, count: usize, name: &dyn Fn(usize) -> u64) -> bool {
        self.edges
            .is_some_and(|(first, last)| count > 0 && (name(0) == first || name(count - 1) == last))
    }

    pub(crate) fn ride(&self, stage: &Stage<'_>, name: &dyn Fn(usize) -> u64) -> Option<Ride> {
        let steady: Vec<Pair> = self
            .pairs
            .iter()
            .copied()
            .filter(|pair| pair.steady)
            .collect();
        if stage.room <= 0.0 || (steady.is_empty() && !self.is_same_list(stage.spans.count(), name))
        {
            return None;
        }
        Plan::new(self, stage, name, steady).ride()
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Course {
    shift: f32,
    velocity: f32,
}

impl Course {
    fn still(shift: f32) -> Course {
        Course {
            shift,
            velocity: 0.0,
        }
    }

    fn below(self, gap: &Gap) -> Course {
        Course {
            shift: self.shift + gap.closing - gap.opening,
            ..self
        }
    }

    fn above(self, gap: &Gap) -> Course {
        Course {
            shift: self.shift - gap.closing + gap.opening,
            ..self
        }
    }
}

struct Gap {
    inserted: Range<usize>,
    leaving: Vec<usize>,
    head: Option<f32>,
    closing: f32,
    opening: f32,
}

struct Courses {
    top: Course,
    rows: Vec<Course>,
    bottom: Course,
}

impl Courses {
    fn above(&self, gap: usize) -> Course {
        gap.checked_sub(1).map_or(self.top, |row| self.rows[row])
    }
}

enum Seed {
    Row(usize, Course),
    AboveGap(usize, Course),
}

struct Walk {
    rows_below: usize,
    down: Course,
    rows_above: usize,
    up: Course,
}

struct Plan<'a, 'b> {
    shuffle: &'a Shuffle,
    stage: &'a Stage<'b>,
    name: &'a dyn Fn(usize) -> u64,
    steady: Vec<Pair>,
    gaps: Vec<Gap>,
    seen_until: Vec<f32>,
    legs: FxHashMap<u64, Leg>,
    ghosts: Vec<Ghost>,
}

impl<'a, 'b> Plan<'a, 'b> {
    fn new(
        shuffle: &'a Shuffle,
        stage: &'a Stage<'b>,
        name: &'a dyn Fn(usize) -> u64,
        steady: Vec<Pair>,
    ) -> Plan<'a, 'b> {
        let mut seen_until = vec![f32::NEG_INFINITY];
        let mut reached = f32::NEG_INFINITY;
        for row in &shuffle.drawn {
            if row.is_seen(stage.room) {
                reached = reached.max(row.foot.min(stage.room));
            }
            seen_until.push(reached);
        }
        let mut plan = Plan {
            shuffle,
            stage,
            name,
            steady,
            gaps: Vec::new(),
            seen_until,
            legs: FxHashMap::default(),
            ghosts: Vec::new(),
        };
        plan.gaps = (0..=plan.steady.len()).map(|at| plan.gap(at)).collect();
        plan
    }

    fn gap(&self, at: usize) -> Gap {
        let room = self.stage.room;
        let bands = self.stage.spans.count();
        let above = at.checked_sub(1).map(|at| self.steady[at]);
        let below = self.steady.get(at).copied();

        let end = below.map_or_else(
            || bands.saturating_sub(self.shuffle.count - self.shuffle.window.end),
            |pair| pair.now,
        );
        let start = above.map_or_else(
            || {
                let limit = below.map_or(bands, |pair| pair.now);
                self.shuffle.window.start.min(limit)
            },
            |pair| pair.now + 1,
        );
        let inserted = start..end.max(start);
        let opening = match inserted.is_empty() {
            true => 0.0,
            false => visible(
                self.stage.top(inserted.start),
                self.stage.top(inserted.end),
                room,
            ),
        };

        let left = above.map_or(0, |pair| pair.was + 1)
            ..below.map_or(self.shuffle.drawn.len(), |pair| pair.was);
        let leaving: Vec<usize> = left
            .filter(|was| self.shuffle.drawn[*was].is_within(room, room * MOMENTUM_REACH))
            .collect();
        let seen = || {
            let rows = leaving.iter().map(|was| &self.shuffle.drawn[*was]);
            rows.filter(|row| row.is_seen(room))
        };
        let head = seen().next().map(|row| row.top);
        let foot = seen().map(|row| row.foot.min(room)).reduce(f32::max);
        let closing = match (head, foot) {
            (Some(head), Some(foot)) => (foot - head).max(0.0),
            _ => 0.0,
        };
        Gap {
            inserted,
            leaving,
            head,
            closing,
            opening,
        }
    }

    fn seed(&self) -> Option<Seed> {
        let room = self.stage.room;
        let resting_shift = |pair: Pair| self.shuffle.resting_top(pair) - self.stage.top(pair.now);
        match self.shuffle.anchor {
            Anchor::Top => {
                let shift = self.stage.offset - self.shuffle.offset;
                Some(Seed::AboveGap(0, Course::still(shift)))
            }
            Anchor::Row(anchor) => {
                let at = self.steady.iter().position(|pair| pair.was == anchor.was)?;
                Some(Seed::Row(at, Course::still(resting_shift(anchor))))
            }
            Anchor::Loose => {
                let leaving = self.gaps.iter().enumerate().find_map(|(at, gap)| {
                    Some((at, gap.head? - self.stage.top(gap.inserted.start)))
                });
                match (leaving, self.steady.first()) {
                    (Some((at, shift)), _) => Some(Seed::AboveGap(at, Course::still(shift))),
                    (None, Some(first)) => {
                        let shift = resting_shift(*first).clamp(-room, room);
                        Some(Seed::Row(0, Course::still(shift)))
                    }
                    (None, None) => None,
                }
            }
        }
    }

    fn steer(&self, seen: Option<Moving>, seen_until: f32, now: usize, along: Course) -> Course {
        let rest = self.stage.top(now);
        match (seen, self.stage.holds(now)) {
            (Some(Moving { top, velocity }), true) => Course {
                shift: top - rest,
                velocity,
            },
            (Some(Moving { top, velocity }), false) => {
                let end = match now >= self.stage.window.end {
                    true => (top - along.shift).max(self.stage.room),
                    false => (top - along.shift).min(-self.stage.spans.height(now)),
                };
                Course {
                    shift: top - end,
                    velocity,
                }
            }
            (None, true) => Course {
                shift: along.shift.max(seen_until - rest),
                ..along
            },
            (None, false) => along,
        }
    }

    fn seen(&self, pair: Pair) -> Option<Moving> {
        let row = &self.shuffle.drawn[pair.was];
        let room = self.stage.room;
        let margin = match self.stage.holds(pair.now) {
            true => 0.0,
            false => room * MOMENTUM_REACH,
        };
        row.is_within(room, margin).then_some(Moving {
            top: row.top,
            velocity: row.velocity,
        })
    }

    fn steer_row(&self, at: usize, along: Course) -> Course {
        let pair = self.steady[at];
        self.steer(self.seen(pair), self.seen_until[pair.was], pair.now, along)
    }

    fn courses(&self) -> Option<Courses> {
        let mut rows = vec![Course::default(); self.steady.len()];
        let mut walk = match self.seed()? {
            Seed::Row(at, along) => {
                rows[at] = self.steer_row(at, along);
                Walk {
                    rows_below: at + 1,
                    down: rows[at].below(&self.gaps[at + 1]),
                    rows_above: at,
                    up: rows[at].above(&self.gaps[at]),
                }
            }
            Seed::AboveGap(at, along) => Walk {
                rows_below: at,
                down: along.below(&self.gaps[at]),
                rows_above: at,
                up: along,
            },
        };
        for at in walk.rows_below..rows.len() {
            rows[at] = self.steer_row(at, walk.down);
            walk.down = rows[at].below(&self.gaps[at + 1]);
        }
        for at in (0..walk.rows_above).rev() {
            rows[at] = self.steer_row(at, walk.up);
            walk.up = rows[at].above(&self.gaps[at]);
        }
        let tail = self.gaps[self.gaps.len() - 1].inserted.end;
        Some(Courses {
            top: walk.up,
            rows,
            bottom: self.steer(None, self.seen_to_the_end(), tail, walk.down),
        })
    }

    fn seen_above(&self, gap: usize) -> f32 {
        let above = gap.checked_sub(1).map(|at| self.steady[at].was + 1);
        self.seen_until[above.unwrap_or(0)]
    }

    fn seen_to_the_end(&self) -> f32 {
        self.seen_until[self.shuffle.drawn.len()]
    }

    fn ride(mut self) -> Option<Ride> {
        let courses = self.courses()?;
        self.arriving(&courses);
        self.steady_rows(&courses);
        self.leaving(&courses);
        let end = self.content_end(&courses);
        let still = self.ghosts.is_empty() && end.rests() && self.legs.values().all(Leg::rests);
        (!still).then(|| {
            Ride::new(
                self.legs,
                self.ghosts,
                end,
                self.stage.hole,
                self.stage.offset,
                self.shuffle.since,
            )
        })
    }

    fn arriving(&mut self, courses: &Courses) {
        let mut gap = 0;
        let mut arrival: Option<(usize, Course)> = None;
        for band in self.stage.window.clone() {
            while gap < self.steady.len() && self.steady[gap].now <= band {
                gap += 1;
            }
            if gap > 0 && self.steady[gap - 1].now == band {
                continue;
            }
            let last = gap == self.steady.len();
            let course = match last && band >= self.gaps[gap].inserted.end {
                true => courses.bottom,
                false => match arrival {
                    Some((opened, course)) if opened == gap => course,
                    _ => {
                        let course =
                            self.steer(None, self.seen_above(gap), band, courses.above(gap));
                        arrival = Some((gap, course));
                        course
                    }
                },
            };
            let leg = Leg::band(band, course.shift, course.velocity);
            self.legs.insert((self.name)(band), leg);
        }
    }

    fn steady_rows(&mut self, courses: &Courses) {
        for (pair, course) in self.steady.iter().zip(&courses.rows) {
            let row = &self.shuffle.drawn[pair.was];
            let name = row.ghost.name;
            if self.stage.holds(pair.now) {
                let leg = Leg::band(pair.now, course.shift, course.velocity);
                self.legs.insert(name, leg);
                continue;
            }
            if self.seen(*pair).is_none() {
                continue;
            }
            let rest = Rest::OutOfView {
                top: row.top - course.shift + self.stage.offset,
                extent: row.extent,
            };
            let leg = Leg::new(rest, Order::row(pair.now), course.shift, course.velocity);
            self.legs.insert(name, leg);
            self.ghosts.push(Ghost {
                id: name,
                name,
                index: pair.now,
                cells: None,
            });
        }
    }

    fn leaving(&mut self, courses: &Courses) {
        for (at, gap) in self.gaps.iter().enumerate() {
            let shift = courses.above(at).shift - gap.opening;
            let ceiling = self.stage.spans.top(gap.inserted.start);
            for (step, was) in gap.leaving.iter().enumerate() {
                let row = &self.shuffle.drawn[*was];
                let Ghost { name, index, .. } = row.ghost;
                if self.shuffle.held == Some(name) {
                    continue;
                }
                let id = match row.resting {
                    None if row.ghost.id != name => row.ghost.id,
                    _ => hash_of((LEFT, name, index, self.shuffle.generation)),
                };
                let rest = Rest::Below {
                    anchor: gap.inserted.start.checked_sub(1),
                    by: row.top - shift + self.stage.offset - ceiling,
                    extent: row.extent,
                };
                let order = Order::leaving(gap.inserted.end, step);
                let leg = Leg::new(rest, order, shift, row.velocity);
                self.legs.insert(id, leg);
                self.ghosts.push(Ghost {
                    id,
                    ..row.ghost.clone()
                });
            }
        }
    }

    fn content_end(&self, courses: &Courses) -> Leg {
        let count = self.stage.spans.count();
        let end = self.shuffle.end;
        let seen = (end.top < self.stage.room).then_some(end);
        let course = self.steer(seen, self.seen_to_the_end(), count, courses.bottom);
        match seen {
            Some(end) if !self.stage.holds(count) => {
                let rest = Rest::OutOfView {
                    top: end.top - course.shift + self.stage.offset,
                    extent: 0.0,
                };
                Leg::new(rest, Order::row(count), course.shift, course.velocity)
            }
            _ => Leg::band(count, course.shift, course.velocity),
        }
    }
}
