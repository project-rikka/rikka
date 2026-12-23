use rikka_types::Rect;
use smallvec::{SmallVec, smallvec};

use crate::scene::audience::{Audience, Viewer};
use crate::scene::node::Rank;

const MAX_RECTS: usize = 16;

const MAX_CHANGES: usize = 24;

const CHANGES_IN_DETAIL: u32 = 64;

const CHANGES_TOLD_APART: u32 = 512;

pub(crate) const MAX_PIECES: usize = 24;

const RECT_COST: f64 = 2048.0;

const ABSENT_AFTER_SCREEN_DRAWS: u32 = 600;

pub(crate) type Pieces = SmallVec<[Rect; 8]>;

pub(crate) fn carve(pieces: &mut Pieces, taken: &Rect) {
    for at in (0..pieces.len()).rev() {
        if pieces[at].intersects(taken) {
            let left = pieces.swap_remove(at).subtract_parts(taken);
            pieces.extend_from_slice(left.as_slice());
        }
    }
}

fn area(rect: &Rect) -> f64 {
    f64::from(rect.width()) * f64::from(rect.height())
}

pub(crate) fn worth_carving(rect: &Rect) -> bool {
    area(rect) > RECT_COST
}

fn wasted_by_joining(one: &Rect, other: &Rect) -> f64 {
    let shared = one.intersection(other).map_or(0.0, |shared| area(&shared));
    area(&one.union(other)) - area(one) - area(other) + shared
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Depth {
    low: Rank,
    high: Rank,
}

impl Depth {
    pub(crate) const ANY: Depth = Depth {
        low: (i32::MIN, 0, 0, 0),
        high: (i32::MAX, u64::MAX, u64::MAX, u64::MAX),
    };

    pub(crate) fn at(rank: Rank) -> Self {
        Self {
            low: rank,
            high: rank,
        }
    }

    pub(crate) fn within_plane(rank: Rank) -> Self {
        let (z, stack, ..) = rank;
        Self {
            low: (z, stack, 0, 0),
            high: rank,
        }
    }

    pub(crate) fn joined(self, other: Depth) -> Self {
        Self {
            low: self.low.min(other.low),
            high: self.high.max(other.high),
        }
    }

    pub(crate) fn reaches_below(self, rank: Rank) -> bool {
        self.low < rank
    }

    pub(crate) fn lies_below(self, rank: Rank) -> bool {
        self.high < rank
    }

    fn covers(self, other: Depth) -> bool {
        self.low <= other.low && self.high >= other.high
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Change {
    pub(crate) rect: Rect,
    pub(crate) depth: Depth,
}

impl Change {
    pub(crate) fn new(rect: Rect, depth: Depth) -> Self {
        Self { rect, depth }
    }

    pub(crate) fn anywhere(rect: Rect) -> Self {
        Self::new(rect, Depth::ANY)
    }

    pub(crate) fn joined(self, other: Change) -> Self {
        if self.rect.is_empty() {
            return other;
        }
        if other.rect.is_empty() {
            return self;
        }
        Self {
            rect: self.rect.union(&other.rect),
            depth: self.depth.joined(other.depth),
        }
    }

    fn covers(&self, other: &Change) -> bool {
        self.rect.contains_rect(&other.rect) && self.depth.covers(other.depth)
    }
}

#[derive(Debug, Default)]
pub(crate) struct ChangeLog {
    full: bool,
    changes: Vec<Change>,
    added: u32,
}

impl ChangeLog {
    pub(crate) fn add(&mut self, change: Change) {
        if self.full || change.rect.is_empty() {
            return;
        }
        self.added += 1;
        let spared = match self.added {
            CHANGES_TOLD_APART.. => f64::INFINITY,
            added => RECT_COST * f64::from(1 + added / CHANGES_IN_DETAIL),
        };
        let mut change = change;
        while let Some(at) = self.partner_of(&change.rect, spared) {
            let partner = self.changes[at];
            if partner.covers(&change) {
                return;
            }
            self.changes.swap_remove(at);
            change = partner.joined(change);
        }
        self.changes.push(change);
    }

    fn partner_of(&self, rect: &Rect, spared: f64) -> Option<usize> {
        let mut cheapest = None;
        let mut least = f64::INFINITY;
        for (at, other) in self.changes.iter().enumerate().rev() {
            let wasted = wasted_by_joining(&other.rect, rect);
            if wasted <= spared {
                return Some(at);
            }
            if wasted < least {
                (cheapest, least) = (Some(at), wasted);
            }
        }
        cheapest.filter(|_| self.changes.len() >= MAX_CHANGES)
    }

    fn mark_full(&mut self) {
        self.full = true;
        self.changes.clear();
    }

    fn reset(&mut self) {
        self.full = false;
        self.changes.clear();
        self.added = 0;
    }

    fn is_empty(&self) -> bool {
        !self.full && self.changes.is_empty()
    }

    fn hand_over(&mut self, into: &mut ChangeLog) {
        into.changes.clear();
        into.added = std::mem::take(&mut self.added);
        into.full = std::mem::take(&mut self.full);
        std::mem::swap(&mut into.changes, &mut self.changes);
    }

    fn receive(&mut self, handed: &mut ChangeLog) {
        if self.is_empty() {
            return handed.hand_over(self);
        }
        match std::mem::take(&mut handed.full) {
            true => {
                self.mark_full();
                handed.changes.clear();
            }
            false => {
                for change in handed.changes.drain(..) {
                    self.add(change);
                }
            }
        }
    }

    fn take_into(&mut self, viewport: Rect, out: &mut Vec<Change>) {
        out.clear();
        self.added = 0;
        if std::mem::take(&mut self.full) {
            self.changes.clear();
            out.push(Change::anywhere(viewport));
            return;
        }
        out.extend(self.changes.drain(..).filter_map(|change| {
            Some(Change {
                rect: change.rect.intersection(&viewport)?,
                ..change
            })
        }));
    }
}

#[derive(Debug, Default)]
pub(crate) struct DamageTracker {
    full: bool,
    rects: Vec<Rect>,
}

impl DamageTracker {
    pub(crate) fn add(&mut self, rect: Rect) {
        if self.full || rect.is_empty() {
            return;
        }
        let mut rect = rect.round_out();
        while let Some(at) = self
            .rects
            .iter()
            .position(|other| wasted_by_joining(other, &rect) <= RECT_COST)
        {
            if self.rects[at].contains_rect(&rect) {
                return;
            }
            rect = rect.union(&self.rects.swap_remove(at));
        }
        self.insert_apart(rect);
        while self.rects.len() > MAX_RECTS {
            self.join_cheapest_pair();
        }
    }

    fn insert_apart(&mut self, rect: Rect) {
        let mut pieces: Pieces = smallvec![rect];
        for other in &self.rects {
            carve(&mut pieces, other);
            if pieces.len() > MAX_PIECES {
                return self.absorb(rect);
            }
        }
        self.rects.extend(pieces);
    }

    fn absorb(&mut self, rect: Rect) {
        let mut rect = rect;
        while let Some(at) = self.rects.iter().position(|other| other.intersects(&rect)) {
            rect = rect.union(&self.rects.swap_remove(at));
        }
        self.rects.push(rect);
    }

    fn join_cheapest_pair(&mut self) {
        let mut cheapest = (0, 1);
        let mut least = f64::INFINITY;
        for (at, one) in self.rects.iter().enumerate() {
            for (further, other) in self.rects.iter().enumerate().skip(at + 1) {
                let wasted = wasted_by_joining(one, other);
                if wasted < least {
                    (cheapest, least) = ((at, further), wasted);
                }
            }
        }
        let other = self.rects.swap_remove(cheapest.1);
        let one = self.rects.swap_remove(cheapest.0);
        self.absorb(one.union(&other));
    }

    pub(crate) fn add_all(&mut self, rects: impl IntoIterator<Item = Rect>) {
        for rect in rects {
            self.add(rect);
        }
    }

    pub(crate) fn add_tracked(&mut self, other: &DamageTracker) {
        match other.full {
            true => self.mark_full(),
            false => self.add_all(other.rects.iter().copied()),
        }
    }

    pub(crate) fn reset(&mut self) {
        self.full = false;
        self.rects.clear();
    }

    pub(crate) fn mark_full(&mut self) {
        self.full = true;
        self.rects.clear();
    }

    pub(crate) fn is_empty(&self) -> bool {
        !self.full && self.rects.is_empty()
    }

    pub(crate) fn take_into(&mut self, viewport: Rect, out: &mut Vec<Rect>) {
        out.clear();
        if std::mem::take(&mut self.full) {
            self.rects.clear();
            out.push(viewport);
            return;
        }
        out.extend(
            self.rects
                .drain(..)
                .filter_map(|rect| rect.intersection(&viewport)),
        );
    }
}

#[derive(Debug)]
pub(crate) struct ViewerDamage {
    viewers: [ChangeLog; Viewer::ALL.len()],
    watched: [bool; Viewer::ALL.len()],
    unseen: [u32; Viewer::ALL.len()],
    dirty_unwatched: [bool; Viewer::ALL.len()],
    is_replaying: bool,
}

impl ViewerDamage {
    pub(crate) fn new() -> Self {
        let mut watched = [false; Viewer::ALL.len()];
        watched[Viewer::Screen.index()] = true;
        Self {
            viewers: Viewer::ALL.map(|_| ChangeLog::default()),
            watched,
            unseen: [0; Viewer::ALL.len()],
            dirty_unwatched: [false; Viewer::ALL.len()],
            is_replaying: false,
        }
    }

    pub(crate) fn replay(&mut self) {
        self.is_replaying = true;
    }

    pub(crate) fn is_replaying(&self) -> bool {
        self.is_replaying
    }

    pub(crate) fn add(&mut self, change: Change) {
        self.add_for(Audience::Everyone, change);
    }

    pub(crate) fn add_for(&mut self, audience: Audience, change: Change) {
        if change.rect.is_empty() || self.is_replaying {
            return;
        }
        for viewer in Viewer::ALL {
            if !audience.admits(viewer) {
                continue;
            }
            let index = viewer.index();
            if self.watched[index] {
                self.viewers[index].add(change);
            } else {
                self.dirty_unwatched[index] = true;
            }
        }
    }

    pub(crate) fn add_outside(&mut self, audience: Audience, change: Change, steady: &[Rect]) {
        if steady.is_empty() || !worth_carving(&change.rect) {
            return self.add_for(audience, change);
        }
        let mut pieces: Pieces = smallvec![change.rect];
        for kept in steady {
            carve(&mut pieces, kept);
        }
        for rect in pieces {
            self.add_for(audience, Change { rect, ..change });
        }
    }

    pub(crate) fn reset(&mut self) {
        for log in &mut self.viewers {
            log.reset();
        }
        self.dirty_unwatched = [false; Viewer::ALL.len()];
    }

    pub(crate) fn mark_full(&mut self) {
        for (index, log) in self.viewers.iter_mut().enumerate() {
            if self.watched[index] {
                log.mark_full();
            } else {
                self.dirty_unwatched[index] = true;
            }
        }
    }

    pub(crate) fn mark_full_for(&mut self, viewer: Viewer) {
        let index = viewer.index();
        self.viewers[index].mark_full();
        if !self.watched[index] {
            self.dirty_unwatched[index] = true;
        }
    }

    pub(crate) fn is_empty_for(&self, viewer: Viewer) -> bool {
        self.watched[viewer.index()] && self.viewers[viewer.index()].is_empty()
    }

    pub(crate) fn take_into(&mut self, viewer: Viewer, viewport: Rect, out: &mut Vec<Change>) {
        let index = viewer.index();
        if !std::mem::replace(&mut self.watched[index], true) {
            self.viewers[index].mark_full();
        }
        self.unseen[index] = 0;
        if viewer == Viewer::Screen {
            self.forget_absent_viewers();
        }
        self.viewers[index].take_into(viewport, out);
    }

    fn forget_absent_viewers(&mut self) {
        for viewer in Viewer::ALL {
            let index = viewer.index();
            if viewer == Viewer::Screen || !self.watched[index] {
                continue;
            }
            self.unseen[index] += 1;
            if self.unseen[index] > ABSENT_AFTER_SCREEN_DRAWS {
                self.watched[index] = false;
                self.viewers[index].reset();
            }
        }
    }

    pub(crate) fn hand_over(&mut self, into: &mut ViewerPending) {
        for (index, ((log, watched), pending)) in self
            .viewers
            .iter_mut()
            .zip(self.watched)
            .zip(&mut into.viewers)
            .enumerate()
        {
            if !watched && std::mem::take(&mut self.dirty_unwatched[index]) {
                log.mark_full();
            }
            log.hand_over(pending);
        }
    }

    pub(crate) fn receive(&mut self, handed: &mut ViewerPending) {
        self.is_replaying = false;
        for ((log, watched), pending) in self
            .viewers
            .iter_mut()
            .zip(self.watched)
            .zip(&mut handed.viewers)
        {
            match watched {
                true => log.receive(pending),
                false => pending.reset(),
            }
        }
    }
}

#[derive(Debug, Default)]
pub(crate) struct ViewerPending {
    viewers: [ChangeLog; Viewer::ALL.len()],
}

impl ViewerPending {
    pub(crate) fn is_empty(&self) -> bool {
        self.viewers.iter().all(ChangeLog::is_empty)
    }
}
