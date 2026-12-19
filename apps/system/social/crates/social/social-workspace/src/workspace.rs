use crate::tree::{Axis, Half, Tree};

pub const MOST_PANES: usize = 4;

const EVEN: f32 = 0.5;
const LEAST_RATIO: f32 = 0.1;
const TOUCHING: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    fn axis(self) -> Axis {
        match self {
            Side::Left | Side::Right => Axis::Row,
            Side::Top | Side::Bottom => Axis::Column,
        }
    }

    fn leads(self) -> bool {
        matches!(self, Side::Left | Side::Top)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug)]
struct Room {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    tree: Tree<PaneId>,
    focus: PaneId,
    next: u32,
}

impl Default for Workspace {
    fn default() -> Self {
        Workspace::new()
    }
}

impl Workspace {
    #[must_use]
    pub fn new() -> Workspace {
        Workspace {
            tree: Tree::Leaf(PaneId(0)),
            focus: PaneId(0),
            next: 1,
        }
    }

    pub fn arrange<'a, T>(&mut self, shape: &'a Tree<T>) -> Option<Vec<(PaneId, &'a T)>> {
        if shape.count() > MOST_PANES {
            return None;
        }
        let mut next = self.next;
        let tree = clamped(shape.map(|_| {
            let pane = PaneId(next);
            next += 1;
            pane
        }));
        let panes: Vec<(PaneId, &T)> = tree
            .leaves()
            .into_iter()
            .copied()
            .zip(shape.leaves())
            .collect();
        self.focus = panes.first().map_or(self.focus, |(pane, _)| *pane);
        self.tree = tree;
        self.next = next;
        Some(panes)
    }

    #[must_use]
    pub fn tree(&self) -> &Tree<PaneId> {
        &self.tree
    }

    #[must_use]
    pub fn panes(&self) -> Vec<PaneId> {
        self.tree.leaves().into_iter().copied().collect()
    }

    #[must_use]
    pub fn focus(&self) -> PaneId {
        self.focus
    }

    #[must_use]
    pub fn holds(&self, pane: PaneId) -> bool {
        self.tree.path_to(&pane).is_some()
    }

    pub fn focus_on(&mut self, pane: PaneId) -> bool {
        if !self.holds(pane) || self.focus == pane {
            return false;
        }
        self.focus = pane;
        true
    }

    #[must_use]
    pub fn is_full(&self) -> bool {
        self.tree.count() >= MOST_PANES
    }

    pub fn split(&mut self, pane: PaneId, side: Side) -> Option<PaneId> {
        if self.is_full() {
            return None;
        }
        let made = PaneId(self.next);
        if !self.insert(pane, side, made) {
            return None;
        }
        self.next += 1;
        self.focus = made;
        Some(made)
    }

    pub fn close(&mut self, pane: PaneId) -> bool {
        let Some(sibling) = self.detach(pane) else {
            return false;
        };
        if self.focus == pane {
            self.focus = sibling;
        }
        true
    }

    pub fn place(&mut self, pane: PaneId, beside: PaneId, side: Side) -> bool {
        if pane == beside || !self.holds(beside) || self.detach(pane).is_none() {
            return false;
        }
        let placed = self.insert(beside, side, pane);
        self.focus = pane;
        placed
    }

    pub fn swap(&mut self, a: PaneId, b: PaneId) -> bool {
        let (Some(at_a), Some(at_b)) = (self.tree.path_to(&a), self.tree.path_to(&b)) else {
            return false;
        };
        if a == b {
            return false;
        }
        if let Some(Tree::Leaf(leaf)) = self.tree.at_mut(&at_a) {
            *leaf = b;
        }
        if let Some(Tree::Leaf(leaf)) = self.tree.at_mut(&at_b) {
            *leaf = a;
        }
        true
    }

    pub fn set_ratio(&mut self, path: &[Half], wanted: f32) {
        if let Some(Tree::Split { ratio, .. }) = self.tree.at_mut(path) {
            *ratio = wanted.clamp(LEAST_RATIO, 1.0 - LEAST_RATIO);
        }
    }

    #[must_use]
    pub fn extents(&self, width: f32, height: f32, gutter: f32) -> Vec<(PaneId, f32, f32)> {
        let mut rooms = Vec::new();
        lay(
            &self.tree,
            Room {
                left: 0.0,
                top: 0.0,
                right: width,
                bottom: height,
            },
            &mut rooms,
        );
        rooms
            .into_iter()
            .map(|(pane, room)| {
                let trim = |start: f32, end: f32, whole: f32| {
                    let lead = if start > 0.0 { gutter / 2.0 } else { 0.0 };
                    let tail = if end < whole { gutter / 2.0 } else { 0.0 };
                    (end - start - lead - tail).max(0.0)
                };
                (
                    pane,
                    trim(room.left, room.right, width),
                    trim(room.top, room.bottom, height),
                )
            })
            .collect()
    }

    #[must_use]
    pub fn neighbour(&self, pane: PaneId, direction: Direction) -> Option<PaneId> {
        let mut rooms = Vec::new();
        lay(
            &self.tree,
            Room {
                left: 0.0,
                top: 0.0,
                right: 1.0,
                bottom: 1.0,
            },
            &mut rooms,
        );
        let (_, from) = *rooms.iter().find(|(id, _)| *id == pane)?;
        rooms
            .iter()
            .filter(|(id, _)| *id != pane)
            .filter_map(|(id, room)| {
                let (gap, overlap) = match direction {
                    Direction::Left => (
                        from.left - room.right,
                        span(from.top, from.bottom, room.top, room.bottom),
                    ),
                    Direction::Right => (
                        room.left - from.right,
                        span(from.top, from.bottom, room.top, room.bottom),
                    ),
                    Direction::Up => (
                        from.top - room.bottom,
                        span(from.left, from.right, room.left, room.right),
                    ),
                    Direction::Down => (
                        room.top - from.bottom,
                        span(from.left, from.right, room.left, room.right),
                    ),
                };
                (gap >= -TOUCHING && overlap > TOUCHING).then_some((*id, gap, overlap))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1).then(b.2.total_cmp(&a.2)))
            .map(|(id, _, _)| id)
    }

    fn insert(&mut self, beside: PaneId, side: Side, made: PaneId) -> bool {
        let Some(path) = self.tree.path_to(&beside) else {
            return false;
        };
        let Some(node) = self.tree.at_mut(&path) else {
            return false;
        };
        let (first, second) = match side.leads() {
            true => (made, beside),
            false => (beside, made),
        };
        *node = Tree::Split {
            axis: side.axis(),
            ratio: EVEN,
            first: Box::new(Tree::Leaf(first)),
            second: Box::new(Tree::Leaf(second)),
        };
        true
    }

    fn detach(&mut self, pane: PaneId) -> Option<PaneId> {
        let path = self.tree.path_to(&pane)?;
        let (last, parent) = path.split_last()?;
        let node = self.tree.at_mut(parent)?;
        let Tree::Split { first, second, .. } = node else {
            return None;
        };
        let kept = match last {
            Half::First => std::mem::replace(second.as_mut(), Tree::Leaf(pane)),
            Half::Second => std::mem::replace(first.as_mut(), Tree::Leaf(pane)),
        };
        let sibling = **kept.leaves().first()?;
        *node = kept;
        Some(sibling)
    }
}

fn clamped(tree: Tree<PaneId>) -> Tree<PaneId> {
    match tree {
        Tree::Leaf(leaf) => Tree::Leaf(leaf),
        Tree::Split {
            axis,
            ratio,
            first,
            second,
        } => Tree::Split {
            axis,
            ratio: match ratio.is_finite() {
                true => ratio.clamp(LEAST_RATIO, 1.0 - LEAST_RATIO),
                false => EVEN,
            },
            first: Box::new(clamped(*first)),
            second: Box::new(clamped(*second)),
        },
    }
}

fn span(a_start: f32, a_end: f32, b_start: f32, b_end: f32) -> f32 {
    a_end.min(b_end) - a_start.max(b_start)
}

fn lay(tree: &Tree<PaneId>, room: Room, into: &mut Vec<(PaneId, Room)>) {
    match tree {
        Tree::Leaf(pane) => into.push((*pane, room)),
        Tree::Split {
            axis,
            ratio,
            first,
            second,
        } => {
            let (lead, rest) = match axis {
                Axis::Row => {
                    let cut = room.left + (room.right - room.left) * ratio;
                    (Room { right: cut, ..room }, Room { left: cut, ..room })
                }
                Axis::Column => {
                    let cut = room.top + (room.bottom - room.top) * ratio;
                    (
                        Room {
                            bottom: cut,
                            ..room
                        },
                        Room { top: cut, ..room },
                    )
                }
            };
            lay(first, lead, into);
            lay(second, rest, into);
        }
    }
}
