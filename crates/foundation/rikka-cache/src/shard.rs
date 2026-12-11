use std::borrow::Borrow;
use std::hash::Hash;
use std::sync::atomic::{AtomicBool, Ordering};

use rustc_hash::FxHashMap;

struct Slot<K, V> {
    key: K,
    value: V,
    cost: usize,
    recent: AtomicBool,
}

impl<K, V> Slot<K, V> {
    #[inline]
    fn touch(&self) {
        if !self.recent.load(Ordering::Relaxed) {
            self.recent.store(true, Ordering::Relaxed);
        }
    }
}

pub(crate) struct Shard<K, V> {
    slots: Vec<Slot<K, V>>,
    index: FxHashMap<K, u32>,
    hand: usize,
    cost: usize,
    budget: usize,
}

impl<K: Clone + Eq + Hash, V> Shard<K, V> {
    pub(crate) fn new(budget: usize) -> Self {
        Self {
            slots: Vec::new(),
            index: FxHashMap::default(),
            hand: 0,
            cost: 0,
            budget,
        }
    }

    #[inline]
    pub(crate) fn find<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let slot = &self.slots[*self.index.get(key)? as usize];
        slot.touch();
        Some(&slot.value)
    }

    pub(crate) fn position(&self, key: &K) -> Option<usize> {
        self.index.get(key).map(|&at| at as usize)
    }

    pub(crate) fn reweigh(&mut self, at: usize, cost: usize) -> &mut V {
        let slot = &mut self.slots[at];
        self.cost = self.cost - slot.cost + cost;
        slot.cost = cost;
        *slot.recent.get_mut() = true;
        &mut slot.value
    }

    pub(crate) fn insert(&mut self, key: K, value: V, cost: usize) -> usize {
        if let Some(at) = self.index.remove(&key) {
            self.remove(at as usize);
        }
        self.make_room(cost);
        let at = self.slots.len();
        self.index.insert(key.clone(), at as u32);
        self.cost += cost;
        self.slots.push(Slot {
            key,
            value,
            cost,
            recent: AtomicBool::new(false),
        });
        at
    }

    pub(crate) fn value(&self, at: usize) -> &V {
        &self.slots[at].value
    }

    pub(crate) fn slot_mut(&mut self, at: usize) -> &mut V {
        &mut self.slots[at].value
    }

    pub(crate) fn len(&self) -> usize {
        self.slots.len()
    }

    pub(crate) fn cost(&self) -> usize {
        self.cost
    }

    fn make_room(&mut self, cost: usize) {
        while self.cost + cost > self.budget && !self.slots.is_empty() {
            let at = self.hand % self.slots.len();
            if *self.slots[at].recent.get_mut() {
                *self.slots[at].recent.get_mut() = false;
                self.hand = at + 1;
                continue;
            }
            self.index.remove(&self.slots[at].key);
            self.remove(at);
            self.hand = at;
        }
    }

    fn remove(&mut self, at: usize) {
        let removed = self.slots.swap_remove(at);
        self.cost -= removed.cost;
        if let Some(moved) = self.slots.get(at)
            && let Some(position) = self.index.get_mut(&moved.key)
        {
            *position = at as u32;
        }
    }
}
