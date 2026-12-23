use rikka_types::{Point, Rect};
use smallvec::SmallVec;

use crate::runtime::layout::{Layouts, Node};
use crate::runtime::table::Table;
use crate::runtime::tree::UiTree;
use crate::style::Axis;
use crate::view::ScrollAnchor;

#[derive(Default)]
pub(crate) struct ScrollAnchors {
    pressed: Option<Point>,
    anchors: Vec<AnchorRecord>,
}

struct AnchorRecord {
    scroller: Node,
    axis: Axis,
    path: Path,
    offset: f32,
    touched: bool,
}

type Path = SmallVec<[Node; 16]>;

impl ScrollAnchors {
    pub(super) fn pressed(&mut self, at: Point) {
        self.pressed = Some(at);
    }

    pub(super) fn clear(&mut self) {
        self.pressed = None;
        self.anchors.clear();
    }

    pub(super) fn take(&mut self, layouts: &Layouts, scroller: Node) -> Option<ScrollAnchor> {
        let index = self
            .anchors
            .iter()
            .position(|anchor| anchor.scroller == scroller)?;
        let anchor = self.anchors.swap_remove(index);
        Some(ScrollAnchor {
            was: anchor.offset,
            is: path_offset(layouts, anchor.axis, &anchor.path),
            touched: anchor.touched,
        })
    }
}

impl UiTree {
    pub(super) fn record_scroll_anchors(&mut self) {
        self.scroll_anchors.anchors.clear();
        let pressed = self.scroll_anchors.pressed;
        for &scroller in &self.scrollers {
            let instance = self.table.get(scroller);
            let Some(axis) = instance.layout.scrolls else {
                continue;
            };
            let state = instance.state.as_ref();
            let placed = self.layouts.rect(scroller);
            let content = self.layouts.content(scroller);
            let shift = instance.widget.children_offset(state, placed, content);
            let kept = instance.widget.scroll_anchor(state);
            let search = AnchorSearch {
                layouts: &self.layouts,
                table: &self.table,
                axis,
            };
            let sight = Sightline {
                from: -axis.coord(shift),
                room: axis.room(placed),
            };
            let under = pressed
                .filter(|_| kept.is_none())
                .and_then(|at| {
                    let bounds = self.table.bounds(&self.layouts, scroller);
                    let within = at - bounds.origin - shift;
                    bounds.contains(at).then(|| search.under(scroller, within))
                })
                .filter(|path| !path.is_empty());
            let touched = under.is_some();
            let path = match (under, kept) {
                (Some(path), _) => path,
                (None, Some(child)) => search.within(scroller, child, sight),
                (None, None) if sight.from > 0.0 => search.first_seen(scroller, sight),
                (None, None) => continue,
            };
            if path.is_empty() {
                continue;
            }
            self.scroll_anchors.anchors.push(AnchorRecord {
                scroller,
                axis,
                offset: path_offset(&self.layouts, axis, &path),
                path,
                touched,
            });
        }
    }
}

#[derive(Clone, Copy)]
struct Sightline {
    from: f32,
    room: f32,
}

impl Sightline {
    fn inside(self, start: f32) -> Sightline {
        Sightline {
            from: self.from - start,
            ..self
        }
    }
}

struct AnchorSearch<'a> {
    layouts: &'a Layouts,
    table: &'a Table,
    axis: Axis,
}

impl AnchorSearch<'_> {
    fn is_laid(&self, node: Node) -> bool {
        self.layouts.was_laid(node) && self.layouts.fixed(node).is_none() && self.table.holds(node)
    }

    fn laid(&self, parent: Node) -> impl Iterator<Item = (Node, Rect)> + '_ {
        self.layouts
            .children(parent)
            .iter()
            .filter(|child| self.is_laid(**child))
            .map(|child| (*child, self.layouts.rect(*child)))
    }

    fn descends(&self, node: Node) -> bool {
        self.table.get(node).layout.scrolls.is_none()
    }

    fn first_seen(&self, scroller: Node, sight: Sightline) -> Path {
        let mut path = Path::new();
        self.descend(scroller, sight, &mut path);
        path
    }

    fn within(&self, scroller: Node, child: usize, sight: Sightline) -> Path {
        let mut path = Path::new();
        let kept = self.layouts.children(scroller).get(child).copied();
        if let Some(kept) = kept.filter(|kept| self.is_laid(*kept)) {
            path.push(kept);
            let start = self.axis.coord(self.layouts.rect(kept).origin);
            if start < sight.from && self.descends(kept) {
                self.descend(kept, sight.inside(start), &mut path);
            }
        }
        path
    }

    fn descend(&self, from: Node, sight: Sightline, path: &mut Path) {
        let (mut at, mut sight) = (from, sight);
        loop {
            let seen = self.laid(at).find_map(|(child, rect)| {
                let (start, end) = span(self.axis, rect);
                (end > start && end > sight.from && start < sight.from + sight.room)
                    .then_some((child, start))
            });
            let Some((child, start)) = seen else {
                return;
            };
            path.push(child);
            if start >= sight.from || !self.descends(child) {
                return;
            }
            sight = sight.inside(start);
            at = child;
        }
    }

    fn under(&self, scroller: Node, at: Point) -> Path {
        let mut path = Path::new();
        let (mut parent, mut at) = (scroller, at);
        loop {
            let along = self.axis.coord(at);
            let mut crossing: Option<(Node, Rect)> = None;
            for (child, rect) in self.laid(parent) {
                let (start, end) = span(self.axis, rect);
                if !(start..end).contains(&along) {
                    continue;
                }
                let (near, far) = span(self.axis.across(), rect);
                if (near..far).contains(&self.axis.across().coord(at)) {
                    crossing = Some((child, rect));
                    break;
                }
                crossing.get_or_insert((child, rect));
            }
            let Some((child, rect)) = crossing else {
                return path;
            };
            path.push(child);
            if !self.descends(child) {
                return path;
            }
            at -= rect.origin;
            parent = child;
        }
    }
}

fn span(axis: Axis, rect: Rect) -> (f32, f32) {
    let start = axis.coord(rect.origin);
    (start, start + axis.room(rect))
}

fn path_offset(layouts: &Layouts, axis: Axis, path: &[Node]) -> f32 {
    path.iter()
        .map(|node| axis.coord(layouts.rect(*node).origin))
        .sum()
}
