use std::time::Instant;

use rikka_seam::net::{SocketClient, socket_path_for};
use rikka_seam::{EventQueue, Request};
use serde::de::DeserializeOwned;

use super::{PATIENCE, SOCKET};

pub(crate) struct Announced {
    _connection: SocketClient,
    events: EventQueue,
}

impl Announced {
    pub(crate) fn subscribe<T: DeserializeOwned>(barrier: Request) -> (Self, T) {
        let path = socket_path_for(SOCKET).expect("runtime directory set");
        let seam = SocketClient::connect(path).expect("session seam socket connects");
        let events = seam.events();
        let reply = seam
            .client()
            .call(barrier)
            .blocking_wait()
            .and_then(|payload| payload.decode())
            .expect("session seam reply after subscribing");
        (
            Self {
                _connection: seam,
                events,
            },
            reply,
        )
    }

    pub(crate) fn until<T: DeserializeOwned>(
        &mut self,
        capability: &str,
        name: &str,
        what: &str,
        mut accept: impl FnMut(&T) -> bool,
    ) -> T {
        let deadline = Instant::now() + PATIENCE;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let delivery = self
                .events
                .next_timeout(remaining)
                .unwrap_or_else(|_| panic!("timed out waiting for {what}"));
            let Some(event) = delivery.event() else {
                continue;
            };
            if event.capability().as_str() != capability || event.name() != name {
                continue;
            }
            let value: T = event.decode().expect("event payload matches its type");
            if accept(&value) {
                return value;
            }
        }
    }
}
