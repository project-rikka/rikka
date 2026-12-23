use std::borrow::Borrow;
use std::fmt;
use std::hash::{BuildHasher, Hash};

use rikka_sync::RwLock;
use rustc_hash::FxBuildHasher;

use crate::shard::Shard;

pub struct Cache<K, V> {
    shards: Box<[RwLock<Shard<K, V>>]>,
    budget: usize,
}

impl<K: Clone + Eq + Hash, V> Cache<K, V> {
    #[must_use]
    pub fn new(budget: usize) -> Self {
        Self::with_shards(budget, 1)
    }

    #[must_use]
    pub fn with_shards(budget: usize, shards: usize) -> Self {
        let count = shards.max(1);
        Self {
            shards: (0..count)
                .map(|_| RwLock::new(Shard::new(budget / count)))
                .collect(),
            budget,
        }
    }

    pub fn get<Q>(&self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
        V: Clone,
    {
        self.get_with(key, V::clone)
    }

    pub fn get_with<Q, R>(&self, key: &Q, read: impl FnOnce(&V) -> R) -> Option<R>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.shards[self.shard_of(key)].read().find(key).map(read)
    }

    pub fn insert(&self, key: K, value: V, cost: usize) {
        let shard = self.shard_of(&key);
        self.shards[shard].write().insert(key, value, cost);
    }

    pub fn replace_with(&self, key: K, make: impl FnOnce(Option<&V>) -> (V, usize)) {
        let index = self.shard_of(&key);
        let mut shard = self.shards[index].write();
        let (value, cost) = make(shard.position(&key).map(|at| shard.value(at)));
        shard.insert(key, value, cost);
    }

    pub fn get_or_try_insert_mut<E>(
        &mut self,
        key: K,
        create: impl FnOnce() -> Result<V, E>,
        cost: impl Fn(&V) -> usize,
    ) -> Result<&mut V, E> {
        let index = self.shard_of(&key);
        let shard = self.shards[index].get_mut();
        if let Some(at) = shard.position(&key) {
            let weight = cost(shard.value(at));
            return Ok(shard.reweigh(at, weight));
        }
        let value = create()?;
        let weight = cost(&value);
        let at = shard.insert(key, value, weight);
        Ok(shard.slot_mut(at))
    }

    /// Drops every entry that was neither read nor written since the sweep before the last one,
    /// unless `is_held` says that something else still holds its value.
    pub fn sweep(&self, is_held: impl Fn(&V) -> bool) {
        for shard in &self.shards {
            shard.write().sweep(&is_held);
        }
    }

    #[must_use]
    pub fn budget(&self) -> usize {
        self.budget
    }

    #[must_use]
    pub fn cost(&self) -> usize {
        self.shards.iter().map(|shard| shard.read().cost()).sum()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.shards.iter().map(|shard| shard.read().len()).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    fn shard_of<Q: Hash + ?Sized>(&self, key: &Q) -> usize {
        let count = self.shards.len();
        if count == 1 {
            return 0;
        }
        let middle = FxBuildHasher.hash_one(key) >> 32 & u64::from(u32::MAX);
        ((middle * count as u64) >> 32) as usize
    }
}

impl<K: Clone + Eq + Hash, V> fmt::Debug for Cache<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cache")
            .field("entries", &self.len())
            .field("cost", &self.cost())
            .field("budget", &self.budget)
            .finish()
    }
}
