use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_channel::oneshot;
use rikka_engine_protocol::messages::{Devtools, to_engine};
use rikka_sync::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::runtime::gate::Gate;

const ATTACHED: &str = "Target.attachedToTarget";
const DETACHED: &str = "Target.detachedFromTarget";

type Outcome = Result<Value>;
type Reply = Box<dyn FnOnce(Outcome) + Send>;

#[must_use]
pub(crate) struct Asked(oneshot::Receiver<Outcome>);

impl Future for Asked {
    type Output = Outcome;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Outcome> {
        Pin::new(&mut self.0)
            .poll(context)
            .map(|outcome| outcome.unwrap_or(Err(Error::EngineExited)))
    }
}

#[derive(Default)]
struct Calls {
    last: u64,
    waiting: HashMap<u64, Reply>,
    closed: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DevtoolsEvent {
    pub session: String,
    pub method: String,
    pub params: Value,
}

pub(crate) struct Cdp {
    gate: Arc<Gate>,
    calls: Mutex<Calls>,
    followers: Mutex<HashMap<String, UnboundedSender<DevtoolsEvent>>>,
}

impl std::fmt::Debug for Cdp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Cdp").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Incoming {
    id: Option<u64>,
    #[serde(default)]
    result: Value,
    error: Option<Failure>,
    #[serde(rename = "sessionId")]
    session: Option<String>,
    method: Option<String>,
    #[serde(default)]
    params: Value,
}

#[derive(Deserialize)]
struct Failure {
    message: String,
}

impl Cdp {
    pub(crate) fn new(gate: &Arc<Gate>) -> Cdp {
        Cdp {
            gate: Arc::clone(gate),
            calls: Mutex::default(),
            followers: Mutex::default(),
        }
    }

    pub(crate) fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        reply: impl FnOnce(Outcome) + Send + 'static,
    ) {
        let id = {
            let mut calls = self.calls.lock();
            if calls.closed {
                drop(calls);
                reply(Err(Error::EngineExited));
                return;
            }
            calls.last += 1;
            let id = calls.last;
            calls.waiting.insert(id, Box::new(reply));
            id
        };
        let mut call = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            call["sessionId"] = session.into();
        }
        self.gate.send(to_engine::Message::Devtools(Devtools {
            message: call.to_string(),
        }));
    }

    pub(crate) fn ask(&self, session: Option<&str>, method: &str, params: Value) -> Asked {
        let (sender, asked) = oneshot::channel();
        self.call(session, method, params, move |outcome| {
            if sender.send(outcome).is_err() {
                tracing::trace!("engine call abandoned by its caller");
            }
        });
        Asked(asked)
    }

    pub(crate) fn follow(&self, session: &str) -> UnboundedReceiver<DevtoolsEvent> {
        let (follower, events) = unbounded();
        let mut followers = self.followers.lock();
        followers.retain(|_, follower| !follower.is_closed());
        followers.insert(session.to_owned(), follower);
        events
    }

    pub(crate) fn receive(&self, message: &str) {
        let incoming: Incoming = match serde_json::from_str(message) {
            Ok(incoming) => incoming,
            Err(error) => {
                tracing::warn!(%error, "malformed DevTools message");
                return;
            }
        };
        let Some(id) = incoming.id else {
            if let (Some(session), Some(method)) = (incoming.session, incoming.method) {
                self.deliver(DevtoolsEvent {
                    session,
                    method,
                    params: incoming.params,
                });
            }
            return;
        };
        let reply = self.calls.lock().waiting.remove(&id);
        if let Some(reply) = reply {
            reply(match incoming.error {
                Some(failure) => Err(Error::Rejected(failure.message)),
                None => Ok(incoming.result),
            });
        }
    }

    fn deliver(&self, event: DevtoolsEvent) {
        let mut followers = self.followers.lock();
        let Some(follower) = followers.get(&event.session).cloned() else {
            return;
        };
        match (event.method.as_str(), event.params["sessionId"].as_str()) {
            (ATTACHED, Some(child)) => {
                followers.insert(child.to_owned(), follower.clone());
            }
            (DETACHED, Some(child)) => {
                followers.remove(child);
            }
            _ => {}
        }
        if follower.unbounded_send(event).is_err() {
            followers.retain(|_, follower| !follower.is_closed());
        }
    }

    pub(crate) fn close(&self) {
        self.followers.lock().clear();
        let waiting = {
            let mut calls = self.calls.lock();
            calls.closed = true;
            std::mem::take(&mut calls.waiting)
        };
        for reply in waiting.into_values() {
            reply(Err(Error::EngineExited));
        }
    }
}
