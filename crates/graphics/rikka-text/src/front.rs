use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};

use crate::text_layout::TextLayout;

const WAYS: usize = 4;

const SETS: usize = 2048;

type Slot = Option<(u64, Weak<TextLayout>)>;

#[derive(Clone, Default)]
#[repr(align(64))]
struct Set([Slot; WAYS]);

struct Front {
    sets: Vec<Set>,
    generation: usize,
}

impl Front {
    fn new() -> Self {
        Self {
            sets: vec![Set::default(); SETS],
            generation: GENERATION.load(Ordering::Relaxed),
        }
    }

    fn set(&mut self, key: u64) -> &mut [Slot; WAYS] {
        let generation = GENERATION.load(Ordering::Relaxed);
        if self.generation != generation {
            self.sets.fill(Set::default());
            self.generation = generation;
        }
        let Set(set) = &mut self.sets[(key ^ (key >> 32)) as usize & (SETS - 1)];
        set
    }
}

static GENERATION: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static FRONT: RefCell<Front> = RefCell::new(Front::new());
}

pub(crate) fn expire() {
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub(crate) fn recall(
    key: u64,
    serves: impl FnOnce(&TextLayout) -> bool,
) -> Option<Arc<TextLayout>> {
    FRONT.with_borrow_mut(|front| {
        let set = front.set(key);
        let way = set
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|(kept, _)| *kept == key))?;
        let Some(found) = set[way].as_ref().and_then(|(_, layout)| layout.upgrade()) else {
            set[way] = None;
            return None;
        };
        if !serves(&found) {
            return None;
        }
        set[..=way].rotate_right(1);
        Some(found)
    })
}

pub(crate) fn keep(key: u64, layout: &Arc<TextLayout>) {
    FRONT.with_borrow_mut(|front| {
        let set = front.set(key);
        let way = set
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|(kept, _)| *kept == key))
            .or_else(|| {
                set.iter().position(|slot| {
                    slot.as_ref()
                        .is_none_or(|(_, layout)| layout.strong_count() == 0)
                })
            })
            .unwrap_or(WAYS - 1);
        set[way] = Some((key, Arc::downgrade(layout)));
        set[..=way].rotate_right(1);
    });
}
