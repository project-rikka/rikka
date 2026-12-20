use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::future::Future;
use std::sync::{Arc, Weak};
use std::thread;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_channel::oneshot;
use futures_util::StreamExt;
use rikka_sync::Mutex;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::actor::ActorId;
use crate::error::{Error, Result};

macro_rules! event_types {
    ($($name:literal),+ $(,)?) => {
        fn event_type(kind: &str) -> Option<&'static str> {
            match kind {
                $($name => Some($name),)+
                _ => None,
            }
        }
    };
}

event_types!(
    "actionsChange",
    "addonListChanged",
    "allocations",
    "anchor-name-change",
    "attributesChange",
    "audit-event",
    "audited",
    "canBeDisabledChange",
    "canBeEnabledChange",
    "changed",
    "colorPickCanceled",
    "colorPicked",
    "consoleAPICall",
    "container-type-change",
    "contentScrolled",
    "descriptionChange",
    "descriptor-destroyed",
    "display-change",
    "documentEvent",
    "documentReady",
    "evaluationResult",
    "fileActivity",
    "forwardingCancelled",
    "frameUpdate",
    "garbage-collection",
    "highlighter-event",
    "indexInParentChange",
    "init",
    "inspectObject",
    "locationChanged",
    "logMessage",
    "mutations",
    "nameChange",
    "networkEvent",
    "networkEventUpdate",
    "newMutations",
    "newSource",
    "overflow-change",
    "pageError",
    "paused",
    "pickerAccessibleCanceled",
    "pickerAccessibleHovered",
    "pickerAccessiblePicked",
    "pickerAccessiblePreviewed",
    "pickerNodeCanceled",
    "pickerNodeHovered",
    "pickerNodePicked",
    "pickerNodePreviewed",
    "processListChanged",
    "profiler-started",
    "profiler-stopped",
    "push-subscription-modified",
    "reflowActivity",
    "registration-changed",
    "reorder",
    "resize",
    "resources-available-array",
    "resources-destroyed-array",
    "resources-updated-array",
    "resumed",
    "root-available",
    "root-destroyed",
    "ruleUpdated",
    "scrollable-change",
    "serviceWorkerRegistrationListChanged",
    "shortcutChange",
    "shutdown",
    "statesChange",
    "storesCleared",
    "storesUpdate",
    "styleSheetUpdated",
    "tabListChanged",
    "tabNavigated",
    "target-available-form",
    "target-destroyed-form",
    "textChange",
    "valueChange",
    "workerListChanged",
);

pub trait Transport: Send + Sync + 'static {
    fn send(&self, packet: Value);
}

impl Transport for rikka_web::DevToolsConnection {
    fn send(&self, packet: Value) {
        rikka_web::DevToolsConnection::send(self, packet);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ActorEvent {
    pub actor: ActorId,
    pub kind: &'static str,
    pub packet: Value,
}

impl ActorEvent {
    pub fn field<T: DeserializeOwned>(&self, name: &str) -> Result<T> {
        let value = self.packet.get(name).cloned().unwrap_or(Value::Null);
        serde_json::from_value(value).map_err(|error| {
            Error::malformed(&self.actor, format!("{} {name}: {error}", self.kind))
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Greeting {
    pub application_type: String,
    pub traits: Value,
}

type Waiter = oneshot::Sender<Result<Value>>;

struct Shared {
    transport: Box<dyn Transport>,
    waiting: Mutex<Waiting>,
    events: UnboundedSender<ActorEvent>,
}

#[derive(Default)]
struct Waiting {
    replies: HashMap<ActorId, VecDeque<Waiter>>,
    closed: bool,
}

#[derive(Clone)]
pub struct Client {
    shared: Arc<Shared>,
}

impl fmt::Debug for Client {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Client")
            .field("closed", &self.is_closed())
            .finish_non_exhaustive()
    }
}

impl Client {
    pub async fn connect(
        transport: impl Transport,
        packets: UnboundedReceiver<Value>,
    ) -> Result<(Client, Greeting, UnboundedReceiver<ActorEvent>)> {
        let (events, received) = unbounded();
        let shared = Arc::new(Shared {
            transport: Box::new(transport),
            waiting: Mutex::new(Waiting::default()),
            events,
        });
        let (greeted, greeting) = oneshot::channel();
        let pump = Arc::downgrade(&shared);
        thread::Builder::new()
            .name("rikka-browser-devtools".into())
            .spawn(move || rikka_worker::block_on(run(pump, packets, greeted)))
            .map_err(|error| {
                Error::Engine(format!("failed to start the devtools reader: {error}"))
            })?;
        let greeting = greeting.await.map_err(|_| Error::Disconnected)?;
        Ok((Client { shared }, greeting, received))
    }

    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.shared.waiting.lock().closed
    }

    pub fn request<T>(
        &self,
        to: &ActorId,
        kind: &str,
        args: Value,
    ) -> impl Future<Output = Result<T>> + Send + 'static + use<T>
    where
        T: DeserializeOwned + Send + 'static,
    {
        let (waiter, reply) = oneshot::channel();
        let actor = to.clone();
        let placed = self.send_awaiting(to, waiter, packet(to, kind, args));
        async move {
            placed?;
            let value = reply.await.map_err(|_| Error::Disconnected)??;
            serde_json::from_value(value).map_err(|error| Error::malformed(&actor, error))
        }
    }

    pub fn tell(&self, to: &ActorId, kind: &str, args: Value) {
        if !self.is_closed() {
            self.shared.transport.send(packet(to, kind, args));
        }
    }

    fn send_awaiting(&self, to: &ActorId, waiter: Waiter, packet: Value) -> Result<()> {
        let mut waiting = self.shared.waiting.lock();
        if waiting.closed {
            return Err(Error::Disconnected);
        }
        waiting
            .replies
            .entry(to.clone())
            .or_default()
            .push_back(waiter);
        self.shared.transport.send(packet);
        Ok(())
    }
}

fn packet(to: &ActorId, kind: &str, args: Value) -> Value {
    let mut fields = match args {
        Value::Object(fields) => fields,
        Value::Null => Map::new(),
        other => {
            tracing::error!(?other, kind, "devtools request arguments must be an object");
            Map::new()
        }
    };
    fields.insert("to".into(), Value::String(to.as_str().to_owned()));
    fields.insert("type".into(), Value::String(kind.to_owned()));
    Value::Object(fields)
}

async fn run(
    shared: Weak<Shared>,
    mut packets: UnboundedReceiver<Value>,
    greeted: oneshot::Sender<Greeting>,
) {
    match packets.next().await {
        Some(packet) => {
            let greeting = Greeting {
                application_type: packet
                    .get("applicationType")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                traits: packet.get("traits").cloned().unwrap_or(Value::Null),
            };
            if greeted.send(greeting).is_err() {
                return;
            }
        }
        None => return,
    }
    while let Some(packet) = packets.next().await {
        let Some(shared) = shared.upgrade() else {
            return;
        };
        shared.receive(packet);
    }
    if let Some(shared) = shared.upgrade() {
        shared.close();
    }
}

impl Shared {
    fn receive(&self, packet: Value) {
        let Some(from) = packet
            .get("from")
            .and_then(Value::as_str)
            .map(ActorId::from)
        else {
            tracing::warn!("devtools packet without an actor");
            return;
        };
        let kind = packet.get("type").and_then(Value::as_str);
        let event = kind.and_then(event_type);
        if let Some(kind) = event {
            self.emit(from, kind, packet);
            return;
        }
        let waiter = {
            let mut waiting = self.waiting.lock();
            let waiter = waiting.replies.get_mut(&from).and_then(VecDeque::pop_front);
            if waiting.replies.get(&from).is_some_and(VecDeque::is_empty) {
                waiting.replies.remove(&from);
            }
            waiter
        };
        match (waiter, kind) {
            (Some(waiter), _) => {
                let _ = waiter.send(reply(&from, packet));
            }
            (None, Some(kind)) => {
                tracing::debug!(actor = %from, kind, "unknown devtools event");
            }
            (None, None) => tracing::debug!(actor = %from, "devtools reply nobody waits for"),
        }
    }

    fn emit(&self, actor: ActorId, kind: &'static str, packet: Value) {
        let _ = self.events.unbounded_send(ActorEvent {
            actor,
            kind,
            packet,
        });
    }

    fn close(&self) {
        let replies = {
            let mut waiting = self.waiting.lock();
            waiting.closed = true;
            std::mem::take(&mut waiting.replies)
        };
        for waiter in replies.into_values().flatten() {
            let _ = waiter.send(Err(Error::Disconnected));
        }
        self.events.close_channel();
    }
}

fn reply(from: &ActorId, packet: Value) -> Result<Value> {
    match packet.get("error").and_then(Value::as_str) {
        Some(error) => Err(Error::Refused {
            actor: from.clone(),
            error: error.to_owned(),
            message: packet
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
        }),
        None => Ok(packet),
    }
}
