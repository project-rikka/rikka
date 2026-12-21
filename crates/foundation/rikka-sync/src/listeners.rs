use std::sync::{Arc, Weak};

use crate::Mutex;

/// A callback for events of type `E`, shared between the caller that keeps it alive and [`Listeners`].
pub type Listener<E> = dyn Fn(E) + Send + Sync;

/// A set of callbacks that hear events only while their callers keep them alive.
pub struct Listeners<E> {
    heard: Mutex<Vec<Weak<Listener<E>>>>,
}

impl<E> Default for Listeners<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<E> Listeners<E> {
    /// An empty set.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            heard: Mutex::new(Vec::new()),
        }
    }

    /// Hears events through `listener` until the caller drops its last `Arc` of it.
    pub fn add(&self, listener: &Arc<Listener<E>>) {
        let mut heard = self.heard.lock();
        heard.retain(|weak| weak.strong_count() > 0);
        heard.push(Arc::downgrade(listener));
    }

    /// Whether any listener is still alive.
    #[must_use]
    pub fn is_heard(&self) -> bool {
        self.heard.lock().iter().any(|weak| weak.strong_count() > 0)
    }
}

impl<E: Copy> Listeners<E> {
    /// Calls every live listener with `event`, outside the set's lock so listeners may add or drop others.
    pub fn tell(&self, event: E) {
        let alive: Vec<Arc<Listener<E>>> = {
            let mut heard = self.heard.lock();
            heard.retain(|weak| weak.strong_count() > 0);
            heard.iter().filter_map(Weak::upgrade).collect()
        };
        for listener in alive {
            listener(event);
        }
    }
}

impl<E> std::fmt::Debug for Listeners<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listeners").finish_non_exhaustive()
    }
}
