use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use futures_channel::oneshot;
use rikka_engine_protocol::messages::{Devtools, to_engine};
use rikka_sync::Mutex;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::runtime::gate::Gate;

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

pub(crate) fn channel() -> (oneshot::Sender<Outcome>, Asked) {
    let (sender, receiver) = oneshot::channel();
    (sender, Asked(receiver))
}

#[derive(Debug)]
pub(crate) struct Occurrence {
    pub(crate) session: Option<String>,
    pub(crate) method: String,
    pub(crate) params: Value,
}

#[derive(Default)]
struct Calls {
    last: u64,
    waiting: HashMap<u64, Reply>,
    closed: bool,
}

pub(crate) struct Cdp {
    gate: Arc<Gate>,
    calls: Mutex<Calls>,
}

impl std::fmt::Debug for Cdp {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Cdp").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Incoming {
    id: Option<u64>,
    #[serde(rename = "sessionId")]
    session: Option<String>,
    method: Option<String>,
    #[serde(default)]
    params: Value,
    #[serde(default)]
    result: Value,
    error: Option<Failure>,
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
        let (sender, asked) = channel();
        self.call(session, method, params, move |outcome| {
            if sender.send(outcome).is_err() {
                tracing::trace!("engine call abandoned by its caller");
            }
        });
        asked
    }

    pub(crate) fn receive(&self, message: &str) -> Option<Occurrence> {
        let incoming: Incoming = serde_json::from_str(message)
            .inspect_err(|error| tracing::warn!(%error, "malformed DevTools message"))
            .ok()?;
        let Some(id) = incoming.id else {
            return Some(Occurrence {
                session: incoming.session,
                method: incoming.method?,
                params: incoming.params,
            });
        };
        let reply = self.calls.lock().waiting.remove(&id)?;
        reply(match incoming.error {
            Some(failure) => Err(Error::Rejected(failure.message)),
            None => Ok(incoming.result),
        });
        None
    }

    pub(crate) fn close(&self) {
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
