use rikka_sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

type Listener = dyn Fn(PlaybackEvent) + Send + Sync;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaybackEvent {
    Progressed,
    Waiting,
    Buffered,
    Finished,
}

#[must_use]
pub struct PlaybackWatch {
    _listener: Arc<Listener>,
}

impl std::fmt::Debug for PlaybackWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaybackWatch").finish_non_exhaustive()
    }
}

#[derive(Default)]
pub struct Listeners {
    listeners: Mutex<Vec<Weak<Listener>>>,
    finished: AtomicBool,
}

impl Listeners {
    pub fn add(&self, listener: Arc<Listener>) -> PlaybackWatch {
        let mut listeners = self.listeners.lock();
        listeners.retain(|listener| listener.strong_count() > 0);
        listeners.push(Arc::downgrade(&listener));
        PlaybackWatch {
            _listener: listener,
        }
    }

    #[must_use]
    pub fn is_heard(&self) -> bool {
        self.listeners
            .lock()
            .iter()
            .any(|listener| listener.strong_count() > 0)
    }

    #[must_use]
    pub fn has_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    pub(crate) fn finish(&self) {
        if !self.finished.swap(true, Ordering::AcqRel) {
            self.tell(PlaybackEvent::Finished);
        }
    }

    pub fn progressed(&self) {
        self.tell(PlaybackEvent::Progressed);
    }

    pub fn waiting(&self) {
        self.tell(PlaybackEvent::Waiting);
    }

    pub fn buffered(&self) {
        self.tell(PlaybackEvent::Buffered);
    }

    fn tell(&self, event: PlaybackEvent) {
        let listeners: Vec<Arc<Listener>> = {
            let mut listeners = self.listeners.lock();
            listeners.retain(|listener| listener.strong_count() > 0);
            listeners.iter().filter_map(Weak::upgrade).collect()
        };
        for listener in listeners {
            listener(event);
        }
    }
}

impl std::fmt::Debug for Listeners {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listeners")
            .field("finished", &self.has_finished())
            .finish_non_exhaustive()
    }
}
