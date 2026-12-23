use std::sync::Arc;

use futures_channel::oneshot;
use rikka_engine_protocol::messages::{self as wire, AnswerScript, Evaluate, to_engine};
use serde_json::{Map, Value};

use crate::error::{Error, Result};
use crate::runtime::core::Reply;
use crate::runtime::gate::Gate;
use crate::session::content::World;
use crate::session::handle::Session;

#[derive(Debug)]
pub struct ScriptMessage {
    pub name: String,
    pub body: Value,
    pub frame_uri: String,
    pub top_frame: bool,
    pub reply: Option<ScriptReply>,
}

impl ScriptMessage {
    pub(crate) fn new(message: wire::ScriptMessage, gate: &Arc<Gate>) -> Option<ScriptMessage> {
        let reply = (message.message > 0).then(|| ScriptReply {
            gate: Arc::clone(gate),
            message: message.message,
            sent: false,
        });
        let body = serde_json::from_str(&message.body)
            .inspect_err(|error| tracing::debug!(%error, "malformed page message"))
            .ok()?;
        Some(ScriptMessage {
            name: message.handler,
            body,
            frame_uri: message.url,
            top_frame: message.top_frame,
            reply,
        })
    }
}

#[derive(Debug)]
pub struct ScriptReply {
    gate: Arc<Gate>,
    message: u32,
    sent: bool,
}

impl ScriptReply {
    pub fn send(self, value: Value) {
        self.send_script(value.to_string());
    }

    pub fn send_script(mut self, expression: impl Into<String>) {
        self.settle(false, expression.into());
    }

    pub fn fail(mut self, reason: impl Into<String>) {
        self.settle(true, reason.into());
    }

    fn settle(&mut self, failed: bool, answer: String) {
        self.sent = true;
        self.gate
            .send(to_engine::Message::AnswerScript(AnswerScript {
                message: self.message,
                failed,
                answer,
            }));
    }
}

impl Drop for ScriptReply {
    fn drop(&mut self) {
        if !self.sent {
            self.settle(true, "nobody answers".to_owned());
        }
    }
}

pub(crate) type Evaluated = oneshot::Sender<Result<Value>>;

pub(crate) fn outcome(evaluated: wire::Evaluated) -> Result<Value> {
    match evaluated.failed {
        true => Err(Error::Rejected(evaluated.result)),
        false => serde_json::from_str(&evaluated.result)
            .map_err(|error| Error::Malformed(error.to_string())),
    }
}

impl Session {
    pub async fn evaluate(&self, source: impl Into<String>, world: &World) -> Result<Value> {
        let (sender, evaluated) = oneshot::channel();
        let runtime = Arc::downgrade(&self.runtime().0);
        let (source, world) = (source.into(), world.wire());
        self.order_with(move |_, tab, _| {
            let Some(runtime) = runtime.upgrade() else {
                return;
            };
            runtime.ask(Reply::Evaluated(sender), |request| {
                to_engine::Message::Evaluate(Evaluate {
                    request,
                    tab,
                    world,
                    source,
                })
            });
        });
        evaluated.await.unwrap_or(Err(Error::Closed))
    }

    pub async fn call(
        &self,
        body: impl Into<String>,
        arguments: Map<String, Value>,
        world: &World,
    ) -> Result<Value> {
        let names: Vec<&str> = arguments.keys().map(String::as_str).collect();
        let values: Vec<String> = arguments.values().map(Value::to_string).collect();
        let expression = format!(
            "(async ({}) => {{\n{}\n}})({})",
            names.join(", "),
            body.into(),
            values.join(", ")
        );
        self.evaluate(expression, world).await
    }
}
