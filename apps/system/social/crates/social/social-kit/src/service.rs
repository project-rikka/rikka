use std::sync::atomic::{AtomicU64, Ordering};

use rikka_symbols::IconGlyph;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Service {
    pub slug: &'static str,
    pub name: &'static str,
    pub mark: IconGlyph,
    pub accent: u32,
    pub mark_background: u32,
    pub signing: Signing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signing {
    Required,
    Optional,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ViewId(u64);

impl ViewId {
    #[must_use]
    pub fn next() -> ViewId {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        ViewId(NEXT.fetch_add(1, Ordering::Relaxed))
    }

    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}
