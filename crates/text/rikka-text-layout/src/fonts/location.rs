use rikka_sync::RwLock;
use std::hash::{Hash, Hasher};
use std::ptr;
use std::sync::LazyLock;

use rikka_text_font::Location;
use rustc_hash::FxHashSet;

#[derive(Clone, Copy, Debug)]
pub struct LocationId(&'static Location);

static DEFAULT: LazyLock<&'static Location> = LazyLock::new(|| Box::leak(Box::default()));

static INTERNED: LazyLock<RwLock<FxHashSet<&'static Location>>> = LazyLock::new(RwLock::default);

impl LocationId {
    #[inline]
    pub fn location(self) -> &'static Location {
        self.0
    }

    pub(crate) fn intern(location: Location) -> Self {
        if location.is_default() {
            return Self::default();
        }
        if let Some(&found) = INTERNED.read().get(&location) {
            return Self(found);
        }
        let mut interned = INTERNED.write();
        if let Some(&found) = interned.get(&location) {
            return Self(found);
        }
        let leaked: &'static Location = Box::leak(Box::new(location));
        interned.insert(leaked);
        Self(leaked)
    }
}

impl Default for LocationId {
    fn default() -> Self {
        Self(*DEFAULT)
    }
}

impl PartialEq for LocationId {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        ptr::eq(self.0, other.0)
    }
}

impl Eq for LocationId {}

impl Hash for LocationId {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        ptr::hash(self.0, state);
    }
}
