use rikka_compositor_geometry::{Direction, Logical, Point, Rect, Size};

use crate::edges::Edges;
use crate::gaps::Gaps;

const MIN_SHARE: f64 = 0.05;
const EVEN: f64 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Axis {
    LeftRight,
    TopBottom,
}

impl Axis {
    fn of(direction: Direction) -> Self {
        match direction.is_horizontal() {
            true => Self::LeftRight,
            false => Self::TopBottom,
        }
    }

    fn longer(tile: Rect<i32, Logical>) -> Self {
        match tile.size.w >= tile.size.h {
            true => Self::LeftRight,
            false => Self::TopBottom,
        }
    }

    fn flipped(self) -> Self {
        match self {
            Self::LeftRight => Self::TopBottom,
            Self::TopBottom => Self::LeftRight,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Preselection<T> {
    pub window: T,
    pub direction: Direction,
}

#[derive(Debug, Clone, Copy)]
struct Opening {
    axis: Axis,
    first: bool,
}

impl Opening {
    fn toward(direction: Direction) -> Self {
        Self {
            axis: Axis::of(direction),
            first: direction.is_backward(),
        }
    }

    fn after(tile: Rect<i32, Logical>) -> Self {
        Self {
            axis: Axis::longer(tile),
            first: false,
        }
    }
}

#[derive(Debug)]
pub struct Tree<T> {
    root: Option<Node<T>>,
    preselection: Option<Preselection<T>>,
}

#[derive(Debug)]
enum Node<T> {
    Leaf(T),
    Split {
        axis: Axis,
        share: f64,
        first: Box<Node<T>>,
        second: Box<Node<T>>,
    },
}

impl<T> Default for Tree<T> {
    fn default() -> Self {
        Self {
            root: None,
            preselection: None,
        }
    }
}

impl<T: Clone + PartialEq> Tree<T> {
    pub fn is_empty(&self) -> bool {
        self.root.is_none()
    }

    pub fn contains(&self, window: &T) -> bool {
        self.root.as_ref().is_some_and(|root| root.contains(window))
    }

    pub fn windows(&self) -> Vec<T> {
        let mut into = Vec::new();
        if let Some(root) = &self.root {
            root.windows(&mut into);
        }
        into
    }

    pub fn insert(&mut self, area: Rect<i32, Logical>, window: T, next_to: Option<&T>) {
        let Some((target, opening)) = self.opening(area, next_to) else {
            self.root = Some(Node::Leaf(window));
            return;
        };
        self.forget_preselection_of(&target);
        if let Some(root) = &mut self.root {
            root.split(&target, window, opening);
        }
    }

    pub fn insert_toward(
        &mut self,
        area: Rect<i32, Logical>,
        window: T,
        next_to: &T,
        direction: Direction,
    ) {
        match &mut self.root {
            Some(root) if root.contains(next_to) => {
                root.split(next_to, window, Opening::toward(direction));
            }
            _ => self.insert(area, window, Some(next_to)),
        }
    }

    pub fn arrival(
        &self,
        area: Rect<i32, Logical>,
        gaps: Gaps,
        next_to: Option<&T>,
    ) -> Rect<i32, Logical> {
        let partitioned = gaps.partitioned(area);
        let (Some(root), Some((target, opening))) = (&self.root, self.opening(area, next_to))
        else {
            return gaps.inset(partitioned);
        };
        let tile = root.rect_of(partitioned, &target).unwrap_or(partitioned);
        let (first, second) = halves(opening.axis, EVEN, tile);
        gaps.inset(if opening.first { first } else { second })
    }

    pub fn remove(&mut self, window: &T) -> bool {
        if !self.contains(window) {
            return false;
        }
        self.forget_preselection_of(window);
        self.root = self.root.take().and_then(|root| root.without(window));
        true
    }

    pub fn tiles(&self, area: Rect<i32, Logical>, gaps: Gaps) -> Vec<(T, Rect<i32, Logical>)> {
        let mut into = Vec::new();
        if let Some(root) = &self.root {
            root.tiles(gaps.partitioned(area), gaps, &mut into);
        }
        into
    }

    pub fn preselection(&self) -> Option<&Preselection<T>> {
        self.preselection.as_ref()
    }

    fn forget_preselection_of(&mut self, window: &T) {
        if self
            .preselection
            .as_ref()
            .is_some_and(|preselection| preselection.window == *window)
        {
            self.preselection = None;
        }
    }

    fn opening(&self, area: Rect<i32, Logical>, next_to: Option<&T>) -> Option<(T, Opening)> {
        let root = self.root.as_ref()?;
        let target = next_to
            .filter(|next_to| root.contains(next_to))
            .or(self
                .preselection
                .as_ref()
                .map(|preselection| &preselection.window))
            .unwrap_or_else(|| root.last())
            .clone();
        let opening = match &self.preselection {
            Some(preselection) if preselection.window == target => {
                Opening::toward(preselection.direction)
            }
            _ => Opening::after(root.rect_of(area, &target).unwrap_or(area)),
        };
        Some((target, opening))
    }
}

impl<T: Clone + PartialEq> Tree<T> {
    pub fn swap(&mut self, one: &T, other: &T) -> bool {
        if one == other || !self.contains(one) || !self.contains(other) {
            return false;
        }
        if let Some(root) = &mut self.root {
            root.swap(one, other);
        }
        true
    }

    pub fn resize(
        &mut self,
        area: Rect<i32, Logical>,
        gaps: Gaps,
        window: &T,
        edges: Edges,
        delta: Point<f64, Logical>,
    ) -> bool {
        let Some(root) = &mut self.root else {
            return false;
        };
        let area = gaps.partitioned(area);
        let mut moved = false;
        if edges.contains(Edges::LEFT) {
            moved |= root.drag(area, window, Axis::LeftRight, false, delta.x);
        } else if edges.contains(Edges::RIGHT) {
            moved |= root.drag(area, window, Axis::LeftRight, true, delta.x);
        }
        if edges.contains(Edges::TOP) {
            moved |= root.drag(area, window, Axis::TopBottom, false, delta.y);
        } else if edges.contains(Edges::BOTTOM) {
            moved |= root.drag(area, window, Axis::TopBottom, true, delta.y);
        }
        moved
    }

    pub fn preselect(&mut self, window: &T, direction: Direction) -> bool {
        if !self.contains(window) {
            return false;
        }
        let wanted = Preselection {
            window: window.clone(),
            direction,
        };
        self.preselection = match &self.preselection {
            Some(preselection) if *preselection == wanted => None,
            _ => Some(wanted),
        };
        true
    }

    pub fn toggle_split(&mut self, window: &T) -> bool {
        match self.root.as_mut().and_then(|root| root.parent_of(window)) {
            Some(Node::Split { axis, .. }) => {
                *axis = axis.flipped();
                true
            }
            _ => false,
        }
    }

    pub fn swap_split(&mut self, window: &T) -> bool {
        match self.root.as_mut().and_then(|root| root.parent_of(window)) {
            Some(Node::Split { first, second, .. }) => {
                std::mem::swap(first, second);
                true
            }
            _ => false,
        }
    }

    pub fn move_to_root(&mut self, window: &T) -> bool {
        let Some(Node::Split {
            axis,
            share,
            first,
            second,
        }) = &self.root
        else {
            return false;
        };
        if first.is_leaf(window) || second.is_leaf(window) || !self.contains(window) {
            return false;
        }
        let (axis, share, in_first) = (*axis, *share, first.contains(window));
        let Some(rest) = self.root.take().and_then(|root| root.without(window)) else {
            return false;
        };
        let (rest, moved) = (Box::new(rest), Box::new(Node::Leaf(window.clone())));
        let (first, second) = match in_first {
            true => (moved, rest),
            false => (rest, moved),
        };
        self.root = Some(Node::Split {
            axis,
            share,
            first,
            second,
        });
        true
    }

    pub fn equalize(&mut self) -> bool {
        self.root.as_mut().is_some_and(Node::equalize)
    }
}

impl<T: Clone + PartialEq> Node<T> {
    fn contains(&self, window: &T) -> bool {
        match self {
            Self::Leaf(leaf) => leaf == window,
            Self::Split { first, second, .. } => first.contains(window) || second.contains(window),
        }
    }

    fn is_leaf(&self, window: &T) -> bool {
        matches!(self, Self::Leaf(leaf) if leaf == window)
    }

    fn windows(&self, into: &mut Vec<T>) {
        match self {
            Self::Leaf(leaf) => into.push(leaf.clone()),
            Self::Split { first, second, .. } => {
                first.windows(into);
                second.windows(into);
            }
        }
    }

    fn last(&self) -> &T {
        match self {
            Self::Leaf(leaf) => leaf,
            Self::Split { second, .. } => second.last(),
        }
    }

    fn parent_of(&mut self, window: &T) -> Option<&mut Self> {
        let parents = match self {
            Self::Leaf(_) => return None,
            Self::Split { first, second, .. } => first.is_leaf(window) || second.is_leaf(window),
        };
        if parents {
            return Some(self);
        }
        match self {
            Self::Leaf(_) => None,
            Self::Split { first, second, .. } => match first.contains(window) {
                true => first.parent_of(window),
                false => second.parent_of(window),
            },
        }
    }

    fn rect_of(&self, area: Rect<i32, Logical>, window: &T) -> Option<Rect<i32, Logical>> {
        match self {
            Self::Leaf(leaf) => (leaf == window).then_some(area),
            Self::Split {
                axis,
                share,
                first,
                second,
            } => {
                let (a, b) = halves(*axis, *share, area);
                first
                    .rect_of(a, window)
                    .or_else(|| second.rect_of(b, window))
            }
        }
    }

    fn tiles(&self, area: Rect<i32, Logical>, gaps: Gaps, into: &mut Vec<(T, Rect<i32, Logical>)>) {
        match self {
            Self::Leaf(leaf) => into.push((leaf.clone(), gaps.inset(area))),
            Self::Split {
                axis,
                share,
                first,
                second,
            } => {
                let (a, b) = halves(*axis, *share, area);
                first.tiles(a, gaps, into);
                second.tiles(b, gaps, into);
            }
        }
    }

    fn split(&mut self, target: &T, window: T, opening: Opening) -> bool {
        match self {
            Self::Leaf(leaf) => {
                if leaf != target {
                    return false;
                }
                let existing = Box::new(std::mem::replace(self, Self::Leaf(window.clone())));
                let arriving = Box::new(Self::Leaf(window));
                let (first, second) = match opening.first {
                    true => (arriving, existing),
                    false => (existing, arriving),
                };
                *self = Self::Split {
                    axis: opening.axis,
                    share: EVEN,
                    first,
                    second,
                };
                true
            }
            Self::Split { first, second, .. } => {
                first.split(target, window.clone(), opening)
                    || second.split(target, window, opening)
            }
        }
    }

    fn without(self, window: &T) -> Option<Self> {
        let Self::Split {
            axis,
            share,
            first,
            second,
        } = self
        else {
            return None;
        };
        let (first, second) = if first.contains(window) {
            match first.without(window) {
                Some(first) => (Box::new(first), second),
                None => return Some(*second),
            }
        } else {
            match second.without(window) {
                Some(second) => (first, Box::new(second)),
                None => return Some(*first),
            }
        };
        Some(Self::Split {
            axis,
            share,
            first,
            second,
        })
    }

    fn swap(&mut self, one: &T, other: &T) {
        match self {
            Self::Leaf(leaf) => {
                if leaf == one {
                    *leaf = other.clone();
                } else if leaf == other {
                    *leaf = one.clone();
                }
            }
            Self::Split { first, second, .. } => {
                first.swap(one, other);
                second.swap(one, other);
            }
        }
    }

    fn equalize(&mut self) -> bool {
        match self {
            Self::Leaf(_) => false,
            Self::Split {
                share,
                first,
                second,
                ..
            } => {
                let changed = *share != EVEN;
                *share = EVEN;
                let first = first.equalize();
                let second = second.equalize();
                changed || first || second
            }
        }
    }

    fn drag(
        &mut self,
        area: Rect<i32, Logical>,
        window: &T,
        axis: Axis,
        in_first: bool,
        delta: f64,
    ) -> bool {
        let Self::Split {
            axis: own,
            share,
            first,
            second,
        } = self
        else {
            return false;
        };
        let (a, b) = halves(*own, *share, area);
        let here = if first.contains(window) {
            true
        } else if second.contains(window) {
            false
        } else {
            return false;
        };
        let (child, child_area) = if here { (first, a) } else { (second, b) };
        if child.drag(child_area, window, axis, in_first, delta) {
            return true;
        }
        if *own != axis || here != in_first {
            return false;
        }
        let span = f64::from(match axis {
            Axis::LeftRight => area.size.w,
            Axis::TopBottom => area.size.h,
        });
        if span <= 0.0 {
            return false;
        }
        let moved = (*share + delta / span).clamp(MIN_SHARE, 1.0 - MIN_SHARE);
        let changed = moved != *share;
        *share = moved;
        changed
    }
}

fn halves(
    axis: Axis,
    share: f64,
    area: Rect<i32, Logical>,
) -> (Rect<i32, Logical>, Rect<i32, Logical>) {
    match axis {
        Axis::LeftRight => {
            let width = (f64::from(area.size.w) * share).round() as i32;
            let width = width.clamp(0, area.size.w);
            (
                Rect::new(area.loc, Size::new(width, area.size.h)),
                Rect::new(
                    area.loc + Point::new(width, 0),
                    Size::new(area.size.w - width, area.size.h),
                ),
            )
        }
        Axis::TopBottom => {
            let height = (f64::from(area.size.h) * share).round() as i32;
            let height = height.clamp(0, area.size.h);
            (
                Rect::new(area.loc, Size::new(area.size.w, height)),
                Rect::new(
                    area.loc + Point::new(0, height),
                    Size::new(area.size.w, area.size.h - height),
                ),
            )
        }
    }
}
