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
struct Answer {
    id: Option<u64>,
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
        let (sender, asked) = oneshot::channel();
        self.call(session, method, params, move |outcome| {
            if sender.send(outcome).is_err() {
                tracing::trace!("engine call abandoned by its caller");
            }
        });
        Asked(asked)
    }

    pub(crate) fn receive(&self, message: &str) {
        let answer: Answer = match serde_json::from_str(message) {
            Ok(answer) => answer,
            Err(error) => {
                tracing::warn!(%error, "malformed DevTools message");
                return;
            }
        };
        let reply = answer
            .id
            .and_then(|id| self.calls.lock().waiting.remove(&id));
        if let Some(reply) = reply {
            reply(match answer.error {
                Some(failure) => Err(Error::Rejected(failure.message)),
                None => Ok(answer.result),
            });
        }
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
