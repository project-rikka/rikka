use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub(crate) const CHUNK_CAPACITY: usize = 1024;

pub(crate) const CHUNK_FILL: usize = 512;

const LINE_BREAK: u8 = b'\n';

static PLANTED: AtomicU64 = AtomicU64::new(0);

pub(crate) type Link = Option<Arc<Node>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Extent {
    pub(crate) bytes: usize,
    pub(crate) chars: usize,
    pub(crate) breaks: usize,
    pub(crate) chunks: usize,
}

impl Extent {
    pub(crate) fn of(text: &str) -> Extent {
        Extent {
            bytes: text.len(),
            chars: text.chars().count(),
            breaks: breaks_in(text.as_bytes()),
            chunks: 1,
        }
    }

    fn joined(self, other: Extent) -> Extent {
        Extent {
            bytes: self.bytes + other.bytes,
            chars: self.chars + other.chars,
            breaks: self.breaks + other.breaks,
            chunks: self.chunks + other.chunks,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
    pub(crate) left: Link,
    pub(crate) right: Link,
    pub(crate) chunk: Arc<String>,
    priority: u64,
    own: Extent,
    whole: Extent,
}

impl Node {
    fn planted(chunk: String) -> Node {
        let own = Extent::of(&chunk);
        Node {
            left: None,
            right: None,
            chunk: Arc::new(chunk),
            priority: priority(),
            own,
            whole: own,
        }
    }

    pub(crate) fn own(&self) -> Extent {
        self.own
    }

    fn measure(&mut self) {
        self.own = Extent::of(&self.chunk);
    }

    fn total(&mut self) {
        self.whole = extent(&self.left)
            .joined(self.own)
            .joined(extent(&self.right));
    }

    fn split_chunk(&mut self, at: usize) -> String {
        match Arc::get_mut(&mut self.chunk) {
            Some(chunk) => chunk.split_off(at),
            None => {
                let (head, tail) = self.chunk.split_at(at);
                let tail = tail.to_owned();
                self.chunk = Arc::new(head.to_owned());
                tail
            }
        }
    }
}

pub(crate) fn extent(link: &Link) -> Extent {
    link.as_ref()
        .map_or_else(Extent::default, |node| node.whole)
}

pub(crate) fn breaks_in(text: &[u8]) -> usize {
    text.iter().filter(|byte| **byte == LINE_BREAK).count()
}

pub(crate) fn after_break(text: &[u8], nth: usize) -> usize {
    text.iter()
        .enumerate()
        .filter(|(_, byte)| **byte == LINE_BREAK)
        .nth(nth)
        .map_or(text.len(), |(at, _)| at + 1)
}

pub(crate) fn planted(text: &str) -> Link {
    let mut tree = None;
    let mut rest = text;
    while !rest.is_empty() {
        let (chunk, later) = rest.split_at(rest.floor_char_boundary(CHUNK_FILL));
        tree = merge(tree, Some(Arc::new(Node::planted(chunk.to_owned()))));
        rest = later;
    }
    tree
}

pub(crate) fn split(link: Link, at: usize) -> (Link, Link) {
    let Some(shared) = link else {
        return (None, None);
    };
    let mut node = Arc::unwrap_or_clone(shared);
    let before = extent(&node.left).bytes;
    let end = before + node.chunk.len();
    if at <= before {
        let (head, tail) = split(node.left.take(), at);
        node.left = tail;
        node.total();
        return (head, Some(Arc::new(node)));
    }
    if at >= end {
        let (head, tail) = split(node.right.take(), at - end);
        node.right = head;
        node.total();
        return (Some(Arc::new(node)), tail);
    }
    let later = Node::planted(node.split_chunk(at - before));
    let tail = merge(Some(Arc::new(later)), node.right.take());
    node.measure();
    node.total();
    (Some(Arc::new(node)), tail)
}

pub(crate) fn merge(head: Link, tail: Link) -> Link {
    let (head, tail) = match (head, tail) {
        (None, rest) | (rest, None) => return rest,
        (Some(head), Some(tail)) => (head, tail),
    };
    if head.priority >= tail.priority {
        let mut node = Arc::unwrap_or_clone(head);
        node.right = merge(node.right.take(), Some(tail));
        node.total();
        Some(Arc::new(node))
    } else {
        let mut node = Arc::unwrap_or_clone(tail);
        node.left = merge(Some(head), node.left.take());
        node.total();
        Some(Arc::new(node))
    }
}

pub(crate) fn grow(link: &mut Link, at: usize, text: &str) -> bool {
    let Some(route) = growth_route(link, at, text.len(), 0) else {
        return false;
    };
    follow(link, route, 0, &mut |chunk, offset| {
        chunk.insert_str(offset, text)
    });
    true
}

pub(crate) fn shrink(link: &mut Link, range: Range<usize>) -> bool {
    let Some(route) = shrink_route(link, range.clone(), 0) else {
        return false;
    };
    let removed = range.len();
    follow(link, route, 0, &mut |chunk, offset| {
        chunk.replace_range(offset..offset + removed, "");
    });
    true
}

#[derive(Clone, Copy)]
struct Route {
    rights: u128,
    depth: u32,
    offset: usize,
}

impl Route {
    fn here(depth: u32, offset: usize) -> Route {
        Route {
            rights: 0,
            depth,
            offset,
        }
    }

    fn through_right(self, depth: u32) -> Route {
        Route {
            rights: self.rights | 1 << depth,
            ..self
        }
    }
}

fn growth_route(link: &Link, at: usize, added: usize, depth: u32) -> Option<Route> {
    let node = link.as_deref().filter(|_| depth < u128::BITS)?;
    let before = extent(&node.left).bytes;
    let end = before + node.chunk.len();
    if at <= before
        && let Some(route) = growth_route(&node.left, at, added, depth + 1)
    {
        return Some(route);
    }
    if before <= at && at <= end && node.chunk.len() + added <= CHUNK_CAPACITY {
        return Some(Route::here(depth, at - before));
    }
    if end <= at {
        return growth_route(&node.right, at - end, added, depth + 1)
            .map(|route| route.through_right(depth));
    }
    None
}

fn shrink_route(link: &Link, range: Range<usize>, depth: u32) -> Option<Route> {
    let node = link.as_deref().filter(|_| depth < u128::BITS)?;
    let before = extent(&node.left).bytes;
    let end = before + node.chunk.len();
    if before <= range.start && range.end <= end && range.len() < node.chunk.len() {
        return Some(Route::here(depth, range.start - before));
    }
    if range.start < end && before < range.end {
        return None;
    }
    if range.end <= before {
        shrink_route(&node.left, range, depth + 1)
    } else {
        shrink_route(&node.right, range.start - end..range.end - end, depth + 1)
            .map(|route| route.through_right(depth))
    }
}

fn follow(link: &mut Link, route: Route, depth: u32, edit: &mut impl FnMut(&mut String, usize)) {
    let Some(shared) = link else {
        return;
    };
    let node = Arc::make_mut(shared);
    if depth == route.depth {
        edit(Arc::make_mut(&mut node.chunk), route.offset);
        node.measure();
    } else if route.rights >> depth & 1 == 0 {
        follow(&mut node.left, route, depth + 1, edit);
    } else {
        follow(&mut node.right, route, depth + 1, edit);
    }
    node.total();
}

fn priority() -> u64 {
    let mut mixed = PLANTED
        .fetch_add(1, Ordering::Relaxed)
        .wrapping_add(1)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}
