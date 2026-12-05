use std::sync::Arc;

use rikka_sync::Mutex;

use crate::frame::Frame;
use crate::status::Status;

#[derive(Debug)]
pub enum Event {
    Status(Status),
    Frame(Frame),
    Disconnected,
}

type Callback = Arc<dyn Fn(Event) + Send + Sync>;

#[derive(Clone, Default)]
pub(crate) struct Watcher {
    callback: Arc<Mutex<Option<Callback>>>,
}

impl Watcher {
    pub(crate) fn set(&self, callback: Callback) {
        *self.callback.lock() = Some(callback);
    }

    pub(crate) fn is_set(&self) -> bool {
        self.callback.lock().is_some()
    }

    pub(crate) fn notify(&self, event: Event) {
        let callback = self.callback.lock().clone();
        if let Some(callback) = callback {
            callback(event);
        }
    }
}

impl std::fmt::Debug for Watcher {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Watcher")
            .field("set", &self.is_set())
            .finish()
    }
}
