use std::ops::{AddAssign, Range, SubAssign};

const LEAF: usize = 32;

const BRANCH: usize = 16;

const REBUILT_FROM: usize = 4;

pub trait Summary: Copy + Default + AddAssign + SubAssign {}

impl<T: Copy + Default + AddAssign + SubAssign> Summary for T {}

#[derive(Clone, Debug)]
pub struct SumTree<T> {
    root: Node<T>,
    len: usize,
    total: T,
}

#[derive(Clone, Debug)]
enum Node<T> {
    Leaf(Vec<T>),
    Branch(Vec<Child<T>>),
}

#[derive(Clone, Debug)]
struct Child<T> {
    node: Node<T>,
    len: usize,
    total: T,
}

impl<T: Summary> Default for SumTree<T> {
    fn default() -> Self {
        Self {
            root: Node::Leaf(Vec::new()),
            len: 0,
            total: T::default(),
        }
    }
}

impl<T: Summary> FromIterator<T> for SumTree<T> {
    fn from_iter<I: IntoIterator<Item = T>>(values: I) -> Self {
        let values: Vec<T> = values.into_iter().collect();
        if values.is_empty() {
            return Self::default();
        }
        let mut level = chunked(values, LEAF, |items| Child::of(Node::Leaf(items)));
        while level.len() > 1 {
            level = chunked(level, BRANCH, |children| Child::of(Node::Branch(children)));
        }
        let Child { node, len, total } = level.pop().expect("a non-empty tree has a root");
        Self {
            root: node,
            len,
            total,
        }
    }
}

impl<T: Summary> SumTree<T> {
    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub fn total(&self) -> T {
        self.total
    }

    #[must_use]
    pub fn get(&self, index: usize) -> Option<T> {
        if index >= self.len {
            return None;
        }
        let mut node = &self.root;
        let mut index = index;
        loop {
            match node {
                Node::Leaf(items) => return items.get(index).copied(),
                Node::Branch(children) => {
                    let (at, within) = locate(children, index);
                    node = &children[at].node;
                    index = within;
                }
            }
        }
    }

    pub fn set(&mut self, index: usize, value: T) -> T {
        assert!(index < self.len, "set at {index} past {} values", self.len);
        let old = set_in(&mut self.root, index, value);
        self.total += value;
        self.total -= old;
        old
    }

    #[must_use]
    pub fn before(&self, index: usize) -> T {
        if index >= self.len {
            return self.total;
        }
        let mut sum = T::default();
        let mut left = index;
        let mut node = &self.root;
        loop {
            match node {
                Node::Leaf(items) => {
                    items[..left].iter().for_each(|&value| sum += value);
                    return sum;
                }
                Node::Branch(children) => {
                    let (at, within) = locate(children, left);
                    children[..at].iter().for_each(|child| sum += child.total);
                    node = &children[at].node;
                    left = within;
                }
            }
        }
    }

    pub fn find(&self, mut fits: impl FnMut(T) -> bool) -> (usize, T) {
        let mut sum = T::default();
        let mut count = 0;
        let mut node = &self.root;
        'descend: loop {
            match node {
                Node::Leaf(items) => {
                    for &value in items {
                        let mut next = sum;
                        next += value;
                        if !fits(next) {
                            break;
                        }
                        sum = next;
                        count += 1;
                    }
                    return (count, sum);
                }
                Node::Branch(children) => {
                    for child in children {
                        let mut next = sum;
                        next += child.total;
                        if !fits(next) {
                            node = &child.node;
                            continue 'descend;
                        }
                        sum = next;
                        count += child.len;
                    }
                    return (count, sum);
                }
            }
        }
    }

    pub fn splice(&mut self, range: Range<usize>, values: impl IntoIterator<Item = T>) {
        assert!(
            range.start <= range.end && range.end <= self.len,
            "splice of {range:?} over {} values",
            self.len
        );
        let values: Vec<T> = values.into_iter().collect();
        if range.len() + values.len() > (self.len / REBUILT_FROM).max(LEAF) {
            let mut all = self.values();
            all.splice(range, values);
            *self = all.into_iter().collect();
            return;
        }
        if !range.is_empty() {
            remove_in(&mut self.root, range.clone());
            self.collapse();
        }
        if !values.is_empty() {
            let grown = insert_in(&mut self.root, range.start, &values);
            self.grow(grown);
        }
        self.len = node_len(&self.root);
        self.total = node_total(&self.root);
    }

    fn values(&self) -> Vec<T> {
        let mut values = Vec::with_capacity(self.len);
        gather(&self.root, &mut values);
        values
    }

    fn collapse(&mut self) {
        loop {
            match &mut self.root {
                Node::Branch(children) if children.len() == 1 => {
                    let only = children.pop().expect("one child");
                    self.root = only.node;
                }
                Node::Branch(children) if children.is_empty() => self.root = Node::Leaf(Vec::new()),
                _ => return,
            }
        }
    }

    fn grow(&mut self, grown: Vec<Child<T>>) {
        if grown.is_empty() {
            return;
        }
        let first = std::mem::replace(&mut self.root, Node::Leaf(Vec::new()));
        let mut level = Vec::with_capacity(grown.len() + 1);
        level.push(Child::of(first));
        level.extend(grown);
        while level.len() > BRANCH {
            level = chunked(level, BRANCH, |children| Child::of(Node::Branch(children)));
        }
        self.root = Node::Branch(level);
    }
}

impl<T: Summary> Child<T> {
    fn of(node: Node<T>) -> Self {
        Child {
            len: node_len(&node),
            total: node_total(&node),
            node,
        }
    }

    fn refresh(&mut self) {
        self.len = node_len(&self.node);
        self.total = node_total(&self.node);
    }

    fn breadth(&self) -> usize {
        match &self.node {
            Node::Leaf(items) => items.len(),
            Node::Branch(children) => children.len(),
        }
    }

    fn capacity(&self) -> usize {
        match &self.node {
            Node::Leaf(_) => LEAF,
            Node::Branch(_) => BRANCH,
        }
    }

    fn absorb(&mut self, next: Child<T>) {
        match (&mut self.node, next.node) {
            (Node::Leaf(items), Node::Leaf(more)) => items.extend(more),
            (Node::Branch(children), Node::Branch(more)) => children.extend(more),
            _ => unreachable!("siblings sit at one depth"),
        }
        self.len += next.len;
        self.total += next.total;
    }
}

fn node_len<T>(node: &Node<T>) -> usize {
    match node {
        Node::Leaf(items) => items.len(),
        Node::Branch(children) => children.iter().map(|child| child.len).sum(),
    }
}

fn node_total<T: Summary>(node: &Node<T>) -> T {
    let mut total = T::default();
    match node {
        Node::Leaf(items) => items.iter().for_each(|&value| total += value),
        Node::Branch(children) => children.iter().for_each(|child| total += child.total),
    }
    total
}

fn locate<T>(children: &[Child<T>], index: usize) -> (usize, usize) {
    let mut left = index;
    for (at, child) in children.iter().enumerate() {
        if left < child.len {
            return (at, left);
        }
        left -= child.len;
    }
    let last = children.len() - 1;
    (last, left + children[last].len)
}

fn chunked<I, O>(items: Vec<I>, most: usize, make: impl Fn(Vec<I>) -> O) -> Vec<O> {
    let pieces = items.len().div_ceil(most).max(1);
    let size = items.len().div_ceil(pieces).max(1);
    let mut items = items.into_iter();
    let mut out = Vec::with_capacity(pieces);
    loop {
        let piece: Vec<I> = items.by_ref().take(size).collect();
        if piece.is_empty() {
            return out;
        }
        out.push(make(piece));
    }
}

fn set_in<T: Summary>(node: &mut Node<T>, index: usize, value: T) -> T {
    match node {
        Node::Leaf(items) => std::mem::replace(&mut items[index], value),
        Node::Branch(children) => {
            let (at, within) = locate(children, index);
            let child = &mut children[at];
            let old = set_in(&mut child.node, within, value);
            child.total += value;
            child.total -= old;
            old
        }
    }
}

fn remove_in<T: Summary>(node: &mut Node<T>, range: Range<usize>) {
    match node {
        Node::Leaf(items) => {
            items.drain(range);
        }
        Node::Branch(children) => {
            let mut start = 0;
            let mut at = 0;
            while at < children.len() && start < range.end {
                let len = children[at].len;
                let end = start + len;
                if range.start >= end {
                    start = end;
                    at += 1;
                    continue;
                }
                let low = range.start.max(start) - start;
                let high = range.end.min(end) - start;
                if low == 0 && high == len {
                    children.remove(at);
                } else {
                    remove_in(&mut children[at].node, low..high);
                    children[at].refresh();
                    at += 1;
                }
                start = end;
            }
            children.retain(|child| child.len > 0);
            merge_small(children);
        }
    }
}

fn merge_small<T: Summary>(children: &mut Vec<Child<T>>) {
    let mut at = 0;
    while at + 1 < children.len() {
        if children[at].breadth() + children[at + 1].breadth() <= children[at].capacity() {
            let next = children.remove(at + 1);
            children[at].absorb(next);
        } else {
            at += 1;
        }
    }
}

fn insert_in<T: Summary>(node: &mut Node<T>, index: usize, values: &[T]) -> Vec<Child<T>> {
    match node {
        Node::Leaf(items) => {
            items.splice(index..index, values.iter().copied());
            split_off(items, LEAF, |items| Child::of(Node::Leaf(items)))
        }
        Node::Branch(children) => {
            let (at, within) = locate(children, index);
            let grown = insert_in(&mut children[at].node, within, values);
            children[at].refresh();
            children.splice(at + 1..at + 1, grown);
            split_off(children, BRANCH, |children| {
                Child::of(Node::Branch(children))
            })
        }
    }
}

fn split_off<I, O>(items: &mut Vec<I>, most: usize, make: impl Fn(Vec<I>) -> O) -> Vec<O> {
    if items.len() <= most {
        return Vec::new();
    }
    let pieces = items.len().div_ceil(most);
    let size = items.len().div_ceil(pieces);
    let rest = items.split_off(size);
    chunked(rest, size, make)
}

fn gather<T: Copy>(node: &Node<T>, into: &mut Vec<T>) {
    match node {
        Node::Leaf(items) => into.extend_from_slice(items),
        Node::Branch(children) => children.iter().for_each(|child| gather(&child.node, into)),
    }
}
