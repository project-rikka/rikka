use rikka_sync::Mutex;
use std::sync::Arc;
use std::time::Duration;

use crate::handle::PlaybackHandle;

struct Watching {
    handle: PlaybackHandle,
    told: Duration,
}

#[derive(Default)]
pub(crate) struct Watched(Mutex<Vec<Watching>>);

impl Watched {
    pub(crate) fn add(&self, handle: PlaybackHandle) {
        let mut watching = self.0.lock();
        if watching
            .iter()
            .any(|known| Arc::ptr_eq(&known.handle.shared, &handle.shared))
        {
            return;
        }
        let told = handle.position();
        watching.push(Watching { handle, told });
    }

    pub(crate) fn report(&self) {
        let mut moved = Vec::new();
        self.0.lock().retain_mut(|watching| {
            let listeners = watching.handle.shared.listeners();
            if listeners.has_finished() || !listeners.is_heard() {
                return false;
            }
            let position = watching.handle.position();
            if !watching.handle.is_paused() && position != watching.told {
                watching.told = position;
                moved.push(Arc::clone(&watching.handle.shared));
            }
            true
        });
        for shared in moved {
            shared.listeners().progressed();
        }
    }
}

impl std::fmt::Debug for Watched {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Watched")
            .field("watching", &self.0.lock().len())
            .finish()
    }
}
