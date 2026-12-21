use rikka_sync::Listener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaybackEvent {
    Progressed,
    Waiting,
    Buffered,
    Finished,
}

#[must_use]
pub struct PlaybackWatch {
    _listener: Arc<Listener<PlaybackEvent>>,
}

impl std::fmt::Debug for PlaybackWatch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlaybackWatch").finish_non_exhaustive()
    }
}

#[derive(Default)]
pub struct Listeners {
    heard: rikka_sync::Listeners<PlaybackEvent>,
    finished: AtomicBool,
}

impl Listeners {
    pub fn add(&self, listener: Arc<Listener<PlaybackEvent>>) -> PlaybackWatch {
        self.heard.add(&listener);
        PlaybackWatch {
            _listener: listener,
        }
    }

    #[must_use]
    pub fn is_heard(&self) -> bool {
        self.heard.is_heard()
    }

    #[must_use]
    pub fn has_finished(&self) -> bool {
        self.finished.load(Ordering::Acquire)
    }

    pub(crate) fn finish(&self) {
        if !self.finished.swap(true, Ordering::AcqRel) {
            self.heard.tell(PlaybackEvent::Finished);
        }
    }

    pub fn progressed(&self) {
        self.heard.tell(PlaybackEvent::Progressed);
    }

    pub fn waiting(&self) {
        self.heard.tell(PlaybackEvent::Waiting);
    }

    pub fn buffered(&self) {
        self.heard.tell(PlaybackEvent::Buffered);
    }
}

impl std::fmt::Debug for Listeners {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listeners")
            .field("finished", &self.has_finished())
            .finish_non_exhaustive()
    }
}
