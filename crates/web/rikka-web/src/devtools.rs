use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use rikka_gecko_protocol::Target;
use rikka_gecko_protocol::rikka::devtools::{Connect, ConnectionId, Disconnect, SendPacket};
use rikka_sync::Mutex;
use serde_json::Value;

use crate::error::Result;
use crate::wire::Link;

#[derive(Debug, Default)]
pub(crate) struct Relay {
    connections: Mutex<HashMap<ConnectionId, UnboundedSender<Value>>>,
    minted: AtomicU32,
}

impl Relay {
    fn open(&self) -> (ConnectionId, UnboundedReceiver<Value>) {
        let connection = ConnectionId(self.minted.fetch_add(1, Ordering::Relaxed));
        let (sender, receiver) = unbounded();
        self.connections.lock().insert(connection, sender);
        (connection, receiver)
    }

    pub(crate) fn closed(&self, connection: ConnectionId) {
        self.connections.lock().remove(&connection);
    }

    pub(crate) fn deliver(&self, connection: ConnectionId, packet: Value) {
        let delivered = self
            .connections
            .lock()
            .get(&connection)
            .is_some_and(|sender| sender.unbounded_send(packet).is_ok());
        if !delivered {
            tracing::debug!(
                connection = connection.0,
                "devtools packet without a reader"
            );
        }
    }

    pub(crate) fn close_all(&self) {
        self.connections.lock().clear();
    }
}

#[derive(Clone, Debug)]
pub struct DevTools {
    link: Arc<Link>,
    relay: Arc<Relay>,
}

impl DevTools {
    pub(crate) fn new(link: &Arc<Link>, relay: &Arc<Relay>) -> DevTools {
        DevTools {
            link: Arc::clone(link),
            relay: Arc::clone(relay),
        }
    }

    pub async fn connect(&self) -> Result<(DevToolsConnection, UnboundedReceiver<Value>)> {
        let (connection, packets) = self.relay.open();
        let opened = DevToolsConnection {
            id: connection,
            link: Arc::clone(&self.link),
            relay: Arc::clone(&self.relay),
        };
        self.link
            .ask(Target::Runtime, &Connect { connection })
            .await?;
        Ok((opened, packets))
    }
}

#[derive(Debug)]
pub struct DevToolsConnection {
    id: ConnectionId,
    link: Arc<Link>,
    relay: Arc<Relay>,
}

impl DevToolsConnection {
    pub fn send(&self, packet: Value) {
        self.link.send(
            Target::Runtime,
            &SendPacket {
                connection: self.id,
                packet,
            },
        );
    }
}

impl Drop for DevToolsConnection {
    fn drop(&mut self) {
        self.relay.closed(self.id);
        if !self.link.is_disconnected() {
            self.link.send(
                Target::Runtime,
                &Disconnect {
                    connection: self.id,
                },
            );
        }
    }
}
