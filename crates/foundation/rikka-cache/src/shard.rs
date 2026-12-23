use std::borrow::Borrow;
use std::hash::Hash;
use std::sync::atomic::{AtomicU8, Ordering};

use rustc_hash::FxHashMap;

const SWEEPS_SURVIVED: u8 = 1;

const SINCE_HAND: u8 = 1;

const SINCE_SWEEP: u8 = 2;

const TOUCHED: u8 = SINCE_HAND | SINCE_SWEEP;

struct Slot<K, V> {
    key: K,
    value: V,
    cost: usize,
    used: AtomicU8,
    idle_sweeps: u8,
}

impl<K, V> Slot<K, V> {
    #[inline]
    fn touch(&self) {
        if self.used.load(Ordering::Relaxed) != TOUCHED {
            self.used.store(TOUCHED, Ordering::Relaxed);
        }
    }

    fn take_use(&mut self, since: u8) -> bool {
        let used = self.used.get_mut();
        let was = *used & since != 0;
        *used &= !since;
        was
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
        *slot.used.get_mut() = TOUCHED;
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
            used: AtomicU8::new(0),
            idle_sweeps: 0,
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

    pub(crate) fn sweep(&mut self, is_held: impl Fn(&V) -> bool) {
        let mut at = 0;
        while let Some(slot) = self.slots.get_mut(at) {
            if slot.take_use(SINCE_SWEEP) {
                slot.idle_sweeps = 0;
            } else if slot.idle_sweeps < SWEEPS_SURVIVED {
                slot.idle_sweeps += 1;
            } else if !is_held(&slot.value) {
                self.index.remove(&self.slots[at].key);
                self.remove(at);
                continue;
            }
            at += 1;
        }
        if self.slots.len() <= self.slots.capacity() / 4 {
            self.slots.shrink_to_fit();
            self.index.shrink_to_fit();
        }
    }

    fn make_room(&mut self, cost: usize) {
        while self.cost + cost > self.budget && !self.slots.is_empty() {
            let at = self.hand % self.slots.len();
            if self.slots[at].take_use(SINCE_HAND) {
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
