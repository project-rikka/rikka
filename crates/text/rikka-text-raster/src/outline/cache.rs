use std::hash::Hash;

use rikka_cache::Cache;

use crate::error::Result;
use crate::outline::prepared::PreparedOutline;

const DEFAULT_BUDGET: usize = 8 << 20;

pub struct OutlineCache<K> {
    outlines: Cache<K, PreparedOutline>,
}

impl<K: Clone + Eq + Hash> Default for OutlineCache<K> {
    fn default() -> Self {
        Self::with_budget(DEFAULT_BUDGET)
    }
}

impl<K: Clone + Eq + Hash> OutlineCache<K> {
    pub fn with_budget(bytes: usize) -> Self {
        Self {
            outlines: Cache::new(bytes),
        }
    }

    pub fn bytes(&self) -> usize {
        self.outlines.cost()
    }

    pub fn len(&self) -> usize {
        self.outlines.len()
    }

    pub fn is_empty(&self) -> bool {
        self.outlines.is_empty()
    }

    pub fn outline(
        &mut self,
        key: K,
        prepare: impl FnOnce(&mut PreparedOutline) -> Result<()>,
    ) -> Result<&mut PreparedOutline> {
        self.outlines.get_or_try_insert_mut(
            key,
            || {
                let mut outline = PreparedOutline::new();
                prepare(&mut outline)?;
                Ok(outline)
            },
            |outline| outline.heap_bytes() + size_of::<PreparedOutline>(),
        )
    }
}

impl<K: Clone + Eq + Hash> std::fmt::Debug for OutlineCache<K> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OutlineCache")
            .field("outlines", &self.outlines.len())
            .field("bytes", &self.outlines.cost())
            .field("budget", &self.outlines.budget())
            .finish()
    }
}
