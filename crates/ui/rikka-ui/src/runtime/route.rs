use rikka_types::Point;
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

use crate::runtime::layout::{Layouts, Node};
use crate::runtime::table::{CULLED, Seen, Table, ZOOMED};
use crate::runtime::zoom::Zoom;
use crate::style::Axis;
use crate::view::Behavior;

const ORDERED_FROM: usize = 64;

const SCANS_BEFORE_ORDERING: u8 = 2;

const ROUNDING_SLACK: f32 = 1.0;

const RELATIVE_SLACK: f32 = 1.0 / 65_536.0;

type Candidates = SmallVec<[u32; 32]>;

#[derive(Debug, Default)]
pub(crate) struct HitRoute {
    nodes: Vec<Node>,
    ids: Vec<u64>,
    anchored: Vec<Node>,
}

impl HitRoute {
    pub(crate) fn path(&self) -> &[Node] {
        &self.nodes
    }

    pub(crate) fn ids(&self) -> &[u64] {
        &self.ids
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    fn clear(&mut self) {
        self.nodes.clear();
        self.ids.clear();
    }

    pub(crate) fn shared_depth(&self, other: &Self) -> usize {
        self.ids
            .iter()
            .zip(&other.ids)
            .take_while(|(left, right)| left == right)
            .count()
    }

    pub(crate) fn hit(
        &mut self,
        table: &Table,
        layouts: &Layouts,
        orders: &mut HitOrders,
        root: Node,
        point: Option<Point>,
        anchored: bool,
    ) -> bool {
        self.clear();
        let Some(point) = point else {
            return false;
        };
        let mut descent = Descent {
            route: self,
            table,
            layouts,
            orders,
        };
        if anchored && descent.hit_anchored(root, point) {
            return true;
        }
        descent.route.clear();
        descent.descend(root, Seen::WINDOW, point)
    }
}

struct Descent<'a> {
    route: &'a mut HitRoute,
    table: &'a Table,
    layouts: &'a Layouts,
    orders: &'a mut HitOrders,
}

impl Descent<'_> {
    fn hit_anchored(&mut self, root: Node, point: Point) -> bool {
        let (table, layouts) = (self.table, self.layouts);
        let mut anchored = std::mem::take(&mut self.route.anchored);
        anchored.clear();
        gather(table, layouts, root, &mut anchored);
        let found = anchored.iter().rev().any(|&node| {
            let route = &mut *self.route;
            route.clear();
            if let Some(parent) = layouts.parent(node) {
                layouts.lineage(parent, &mut route.nodes);
            }
            route
                .ids
                .extend(route.nodes.iter().map(|&step| table.get(step).id));
            let within = route.nodes.iter().fold(point, |at, &step| {
                Zoom::of(table, step).map_or(at, |zoom| zoom.unzoom(at))
            });
            self.descend(node, table.seen(layouts, node), within)
        });
        self.route.anchored = anchored;
        found
    }

    fn descend(&mut self, node: Node, seen: Seen, point: Point) -> bool {
        let (table, layouts) = (self.table, self.layouts);
        let zoom = Zoom::of(table, node);
        let reached = match zoom {
            Some(_) => !table.has(node, CULLED),
            None => seen.reaches(table, node, point),
        };
        if !reached || table.behavior(node).has(Behavior::INERT) {
            return false;
        }
        self.route.nodes.push(node);
        self.route.ids.push(table.get(node).id);
        let within = zoom.map_or(point, |zoom| zoom.unzoom(point));
        let inside = seen.within(table, node);
        let children = layouts.children(node);
        let mut candidates = Candidates::new();
        let hit = match self.orders.candidates(
            table,
            node,
            children,
            within - inside.origin,
            &mut candidates,
        ) {
            true => candidates
                .iter()
                .rev()
                .any(|&at| self.descend(children[at as usize], inside, within)),
            false => children
                .iter()
                .rev()
                .any(|&child| self.descend(child, inside, within)),
        };
        if hit || seen.contains(table, node, point) {
            return true;
        }
        self.route.nodes.pop();
        self.route.ids.pop();
        false
    }
}

#[derive(Debug, Default)]
pub(crate) struct HitOrders {
    orders: FxHashMap<Node, (u64, Ordering)>,
    spare: Vec<Order>,
}

#[derive(Debug)]
enum Ordering {
    Scanned(u8),
    Ordered(Order),
    Unordered,
}

impl HitOrders {
    pub(crate) fn forget(&mut self, node: Node) {
        if let Some((_, ordering)) = self.orders.remove(&node) {
            self.recycle(ordering);
        }
    }

    fn recycle(&mut self, ordering: Ordering) {
        if let Ordering::Ordered(order) = ordering {
            self.spare.push(order);
        }
    }

    fn candidates(
        &mut self,
        table: &Table,
        node: Node,
        children: &[Node],
        point: Point,
        into: &mut Candidates,
    ) -> bool {
        if children.len() < ORDERED_FROM {
            return false;
        }
        let islands = &table.islands;
        let version = islands
            .holding_children(node)
            .map_or(0, |island| islands.version(island));
        let (held, ordering) = self
            .orders
            .entry(node)
            .or_insert((version, Ordering::Scanned(0)));
        if *held != version {
            *held = version;
            let stale = std::mem::replace(ordering, Ordering::Scanned(0));
            self.recycle(stale);
            return self.candidates(table, node, children, point, into);
        }
        if let Ordering::Scanned(scans) = ordering
            && *scans < SCANS_BEFORE_ORDERING
        {
            *scans += 1;
            return false;
        }
        if let Ordering::Scanned(_) = ordering {
            let mut order = self.spare.pop().unwrap_or_default();
            *ordering = match order.index(table, children) {
                true => Ordering::Ordered(order),
                false => {
                    self.spare.push(order);
                    Ordering::Unordered
                }
            };
        }
        match ordering {
            Ordering::Ordered(order) => {
                order.candidates(point, into);
                true
            }
            Ordering::Scanned(_) | Ordering::Unordered => false,
        }
    }
}

#[derive(Debug, Default)]
struct Order {
    axis: Axis,
    positions: Vec<u32>,
    low: Vec<f32>,
    high: Vec<f32>,
    magnitude: f32,
}

impl Order {
    fn index(&mut self, table: &Table, children: &[Node]) -> bool {
        self.positions.clear();
        for (at, &child) in children.iter().enumerate() {
            if table.has(child, CULLED) {
                continue;
            }
            if table.has(child, ZOOMED) {
                return false;
            }
            self.positions.push(at as u32);
        }
        [Axis::Vertical, Axis::Horizontal]
            .into_iter()
            .any(|axis| self.spread(table, children, axis))
    }

    fn spread(&mut self, table: &Table, children: &[Node], axis: Axis) -> bool {
        self.axis = axis;
        self.low.clear();
        self.high.clear();
        self.magnitude = 0.0;
        for &at in &self.positions {
            let extent = table.extent(children[at as usize]);
            let (low, high) = match axis {
                Axis::Vertical => (extent.min_y(), extent.max_y()),
                Axis::Horizontal => (extent.min_x(), extent.max_x()),
            };
            let ascending = self
                .low
                .last()
                .zip(self.high.last())
                .is_none_or(|(&before_low, &before_high)| before_low <= low && before_high <= high);
            if !(ascending && low.is_finite() && high.is_finite()) {
                return false;
            }
            self.low.push(low);
            self.high.push(high);
            self.magnitude = self.magnitude.max(low.abs()).max(high.abs());
        }
        true
    }

    fn candidates(&self, point: Point, into: &mut Candidates) {
        let along = match self.axis {
            Axis::Vertical => point.y,
            Axis::Horizontal => point.x,
        };
        let slack = ROUNDING_SLACK + (along.abs() + self.magnitude) * RELATIVE_SLACK;
        let first = self.high.partition_point(|&high| high < along - slack);
        let end = self.low.partition_point(|&low| low <= along + slack);
        if first < end {
            into.extend_from_slice(&self.positions[first..end]);
        }
    }
}

fn gather(table: &Table, layouts: &Layouts, node: Node, anchored: &mut Vec<Node>) {
    for &child in layouts.children(node) {
        let instance = table.get(child);
        if table.has(child, CULLED) || !instance.paints_offscreen {
            continue;
        }
        if instance.anchor.is_some() {
            anchored.push(child);
        }
        gather(table, layouts, child, anchored);
    }
}
