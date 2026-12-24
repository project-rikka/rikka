use std::collections::HashMap;
use std::hash::Hash;
use std::time::{Duration, Instant};

use rikka_sync::Mutex;

const FRESH_FOR: Duration = Duration::from_secs(15 * 60);
const MOST: usize = 64;

#[derive(Debug)]
pub(crate) struct Recent<K, V> {
    entries: Mutex<HashMap<K, (Instant, V)>>,
}

impl<K: Eq + Hash + Clone, V: Clone> Recent<K, V> {
    pub(crate) fn new() -> Recent<K, V> {
        Recent {
            entries: Mutex::new(HashMap::new()),
        }
    }

    pub(crate) fn get(&self, key: &K) -> Option<V> {
        self.entries
            .lock()
            .get(key)
            .filter(|(kept, _)| kept.elapsed() < FRESH_FOR)
            .map(|(_, value)| value.clone())
    }

    pub(crate) fn keep(&self, key: K, value: V) {
        let mut entries = self.entries.lock();
        entries.retain(|_, (kept, _)| kept.elapsed() < FRESH_FOR);
        if entries.len() >= MOST
            && let Some(oldest) = entries
                .iter()
                .min_by_key(|(_, (kept, _))| *kept)
                .map(|(key, _)| key.clone())
        {
            entries.remove(&oldest);
        }
        entries.insert(key, (Instant::now(), value));
    }
}
