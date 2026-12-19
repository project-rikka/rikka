use std::collections::HashMap;
use std::fmt::Display;
use std::hash::Hash;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Loadable<T> {
    Loading,
    Ready(T),
    Failed(String),
}

impl<T> Loadable<T> {
    pub fn ready(&self) -> Option<&T> {
        match self {
            Loadable::Ready(value) => Some(value),
            _ => None,
        }
    }

    pub fn from_result<E: Display>(result: Result<T, E>) -> Loadable<T> {
        match result {
            Ok(value) => Loadable::Ready(value),
            Err(error) => Loadable::Failed(error.to_string()),
        }
    }
}

#[derive(Debug)]
pub struct Shelf<K, V> {
    items: HashMap<K, (Loadable<V>, u64)>,
    capacity: usize,
    clock: u64,
}

impl<K: Clone + Eq + Hash, V> Shelf<K, V> {
    #[must_use]
    pub fn new(capacity: usize) -> Shelf<K, V> {
        Shelf {
            items: HashMap::new(),
            capacity,
            clock: 0,
        }
    }

    pub fn get(&self, key: &K) -> Option<&Loadable<V>> {
        self.items.get(key).map(|(value, _)| value)
    }

    pub fn ready(&self, key: &K) -> Option<&V> {
        self.get(key).and_then(Loadable::ready)
    }

    pub fn ready_mut(&mut self, key: &K) -> Option<&mut V> {
        match self.items.get_mut(key) {
            Some((Loadable::Ready(value), _)) => Some(value),
            _ => None,
        }
    }

    pub fn begin(&mut self, key: &K) -> bool {
        self.clock += 1;
        let clock = self.clock;
        match self.items.get_mut(key) {
            Some((Loadable::Failed(_), _)) | None => {
                self.items.insert(key.clone(), (Loadable::Loading, clock));
                self.evict();
                true
            }
            Some((_, used)) => {
                *used = clock;
                false
            }
        }
    }

    pub fn land<E: Display>(&mut self, key: &K, result: Result<V, E>) {
        self.clock += 1;
        self.items
            .insert(key.clone(), (Loadable::from_result(result), self.clock));
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut V> {
        self.items
            .values_mut()
            .filter_map(|(value, _)| match value {
                Loadable::Ready(value) => Some(value),
                _ => None,
            })
    }

    pub fn forget(&mut self, key: &K) {
        self.items.remove(key);
    }

    pub fn clear(&mut self) {
        self.items.clear();
    }

    fn evict(&mut self) {
        let surplus = self.items.len().saturating_sub(self.capacity);
        if surplus == 0 {
            return;
        }
        let mut ages: Vec<(u64, K)> = self
            .items
            .iter()
            .map(|(key, (_, used))| (*used, key.clone()))
            .collect();
        ages.sort_unstable_by_key(|(used, _)| *used);
        for (_, key) in ages.into_iter().take(surplus) {
            self.items.remove(&key);
        }
    }
}
