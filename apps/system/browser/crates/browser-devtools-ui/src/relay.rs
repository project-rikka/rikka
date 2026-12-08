use std::sync::Arc;
use std::thread;

use browser_devtools::ActorEvent;
use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use rikka_sync::Mutex;

#[derive(Clone, Debug, Default)]
pub(crate) struct Relay {
    shared: Arc<Mutex<Shared>>,
}

#[derive(Debug, Default)]
struct Shared {
    reader: Option<UnboundedSender<ActorEvent>>,
    waiting: Vec<ActorEvent>,
    ended: bool,
}

impl Relay {
    pub(crate) fn start(mut events: UnboundedReceiver<ActorEvent>) -> Relay {
        let relay = Relay::default();
        let pump = relay.clone();
        let spawned = thread::Builder::new()
            .name("rikka-browser-devtools-relay".into())
            .spawn(move || {
                rikka_worker::block_on(async move {
                    while let Some(event) = events.next().await {
                        pump.deliver(event);
                    }
                    pump.end();
                });
            });
        if let Err(error) = spawned {
            tracing::error!(%error, "failed to start the devtools event relay");
            relay.end();
        }
        relay
    }

    fn deliver(&self, event: ActorEvent) {
        let mut shared = self.shared.lock();
        let undelivered = match &shared.reader {
            Some(reader) => reader
                .unbounded_send(event)
                .err()
                .map(|error| error.into_inner()),
            None => Some(event),
        };
        if let Some(event) = undelivered {
            shared.reader = None;
            shared.waiting.push(event);
        }
    }

    fn end(&self) {
        let mut shared = self.shared.lock();
        shared.ended = true;
        shared.reader = None;
    }

    pub(crate) fn subscribe(&self) -> UnboundedReceiver<ActorEvent> {
        let (reader, events) = unbounded();
        let mut shared = self.shared.lock();
        for event in shared.waiting.drain(..) {
            let _ = reader.unbounded_send(event);
        }
        match shared.ended {
            true => reader.close_channel(),
            false => shared.reader = Some(reader),
        }
        events
    }
}
