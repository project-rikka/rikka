use std::os::fd::OwnedFd;
use std::sync::Arc;

use rikka_engine_protocol::messages::to_engine;
use rikka_sync::Mutex;

use crate::display::Hub;

type Held = (to_engine::Message, Vec<OwnedFd>);

pub(crate) struct Gate {
    hub: Arc<Hub>,
    held: Mutex<Option<Vec<Held>>>,
}

impl std::fmt::Debug for Gate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Gate").finish_non_exhaustive()
    }
}

impl Gate {
    pub(crate) fn new(hub: &Arc<Hub>) -> Gate {
        Gate {
            hub: Arc::clone(hub),
            held: Mutex::new(Some(Vec::new())),
        }
    }

    pub(crate) fn send(&self, message: to_engine::Message) {
        self.send_with(message, Vec::new());
    }

    pub(crate) fn send_with(&self, message: to_engine::Message, descriptors: Vec<OwnedFd>) {
        let mut held = self.held.lock();
        match held.as_mut() {
            Some(held) => held.push((message, descriptors)),
            None => self.hub.send_with(message, descriptors),
        }
    }

    pub(crate) fn open(&self) {
        let mut held = self.held.lock();
        for (message, descriptors) in held.take().unwrap_or_default() {
            self.hub.send_with(message, descriptors);
        }
    }
}
