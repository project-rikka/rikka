use std::collections::BTreeMap;
use std::future::Future;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::{Front, LongString};
use crate::grip::Grip;

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceForm {
    pub actor: ActorId,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub extension_name: Option<String>,
    #[serde(default)]
    pub is_black_boxed: bool,
    #[serde(default, rename = "sourceMapBaseURL")]
    pub source_map_base_url: Option<String>,
    #[serde(default, rename = "sourceMapURL")]
    pub source_map_url: Option<String>,
    #[serde(default)]
    pub introduction_type: Option<String>,
    #[serde(default)]
    pub is_inline_source: bool,
    #[serde(default)]
    pub source_start_line: u32,
    #[serde(default)]
    pub source_start_column: u32,
    #[serde(default)]
    pub source_length: Option<u64>,
}

impl SourceForm {
    #[must_use]
    pub fn from_resource(value: &Value) -> Option<SourceForm> {
        serde_json::from_value(value.clone()).ok()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SourceText {
    pub text: String,
    pub content_type: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source(Front);

impl Source {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Source {
        Source(Front::new(client, actor))
    }

    pub fn text(&self) -> impl Future<Output = Result<SourceText>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("source", json!({}));
        let client = self.0.client().clone();
        async move {
            let reply = reply.await?;
            let body = reply
                .get("source")
                .and_then(LongString::from_value)
                .unwrap_or_default();
            Ok(SourceText {
                text: body.fetch(&client).await?,
                content_type: reply
                    .get("contentType")
                    .and_then(Value::as_str)
                    .unwrap_or("text/javascript")
                    .to_owned(),
            })
        }
    }

    pub fn breakable_lines(
        &self,
    ) -> impl Future<Output = Result<Vec<u32>>> + Send + 'static + use<> {
        self.0.field("getBreakableLines", json!({}), "lines")
    }

    pub fn breakpoint_positions(
        &self,
        lines: Option<(u32, u32)>,
    ) -> impl Future<Output = Result<BTreeMap<u32, Vec<u32>>>> + Send + 'static + use<> {
        let query = lines.map(|(start, end)| {
            json!({
                "start": { "line": start, "column": 0 },
                "end": { "line": end, "column": u32::MAX },
            })
        });
        let reply = self.0.field::<Map<String, Value>>(
            "getBreakpointPositionsCompressed",
            json!({ "query": query }),
            "positions",
        );
        async move {
            Ok(reply
                .await?
                .into_iter()
                .filter_map(|(line, columns)| {
                    let columns = columns
                        .as_array()?
                        .iter()
                        .filter_map(|column| column.as_u64().map(|column| column as u32))
                        .collect();
                    Some((line.parse().ok()?, columns))
                })
                .collect())
        }
    }

    pub fn blackbox(
        &self,
        blackboxed: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        let kind = match blackboxed {
            true => "blackbox",
            false => "unblackbox",
        };
        self.0.done(kind, json!({ "range": null }))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Where {
    pub actor: ActorId,
    #[serde(default)]
    pub line: u32,
    #[serde(default)]
    pub column: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameForm {
    pub actor: ActorId,
    pub kind: String,
    pub display_name: Option<String>,
    pub this: Option<Grip>,
    pub arguments: Vec<Grip>,
    pub location: Option<Where>,
    pub async_cause: Option<String>,
    pub oldest: bool,
}

impl FrameForm {
    #[must_use]
    pub fn from_value(value: &Value) -> Option<FrameForm> {
        Some(FrameForm {
            actor: ActorId::from(value.get("actor")?.as_str()?),
            kind: value
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("call")
                .to_owned(),
            display_name: value
                .get("displayName")
                .and_then(Value::as_str)
                .map(str::to_owned),
            this: value.get("this").map(Grip::from_value),
            arguments: value
                .get("arguments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(Grip::from_value)
                .collect(),
            location: value
                .get("where")
                .and_then(|location| serde_json::from_value(location.clone()).ok()),
            async_cause: value
                .get("asyncCause")
                .and_then(Value::as_str)
                .map(str::to_owned),
            oldest: value
                .get("oldest")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    pub name: String,
    pub value: Grip,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Scope {
    pub actor: ActorId,
    pub kind: String,
    pub scope_kind: Option<String>,
    pub function_name: Option<String>,
    pub object: Option<Grip>,
    pub arguments: Vec<Binding>,
    pub variables: Vec<Binding>,
}

impl Scope {
    fn chain(mut value: Option<&Value>) -> Vec<Scope> {
        let mut scopes = Vec::new();
        while let Some(environment) = value {
            let Some(actor) = environment.get("actor").and_then(Value::as_str) else {
                break;
            };
            let bindings = environment.get("bindings");
            let binding = |entry: (&String, &Value)| Binding {
                name: entry.0.clone(),
                value: entry
                    .1
                    .get("value")
                    .map_or(Grip::Undefined, Grip::from_value),
            };
            scopes.push(Scope {
                actor: ActorId::from(actor),
                kind: environment
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("block")
                    .to_owned(),
                scope_kind: environment
                    .get("scopeKind")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                function_name: environment
                    .get("function")
                    .and_then(|function| function.get("displayName"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                object: environment.get("object").map(Grip::from_value),
                arguments: bindings
                    .and_then(|bindings| bindings.get("arguments"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_object)
                    .flat_map(|argument| argument.iter().map(binding).collect::<Vec<_>>())
                    .collect(),
                variables: bindings
                    .and_then(|bindings| bindings.get("variables"))
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .map(binding)
                    .collect(),
            });
            value = environment.get("parent");
        }
        scopes
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PauseState {
    pub why: String,
    pub reason: Value,
    pub frame: Option<FrameForm>,
}

impl PauseState {
    #[must_use]
    pub fn from_resource(value: &Value) -> Option<PauseState> {
        if value.get("state").and_then(Value::as_str) != Some("paused") {
            return None;
        }
        let reason = value.get("why").cloned().unwrap_or(Value::Null);
        Some(PauseState {
            why: reason
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            reason,
            frame: value.get("frame").and_then(FrameForm::from_value),
        })
    }

    #[must_use]
    pub fn exception(&self) -> Option<Grip> {
        self.reason.get("exception").map(Grip::from_value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Over,
    In,
    Out,
    Restart,
}

impl Step {
    const fn name(self) -> &'static str {
        match self {
            Step::Over => "next",
            Step::In => "step",
            Step::Out => "finish",
            Step::Restart => "restart",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EventBreakpointGroup {
    pub name: String,
    #[serde(default)]
    pub events: Vec<EventBreakpoint>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EventBreakpoint {
    pub id: String,
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Thread(Front);

impl Thread {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Thread {
        Thread(Front::new(client, actor))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn resume(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "resume",
            json!({ "resumeLimit": null, "frameActorID": null }),
        )
    }

    pub fn step(
        &self,
        step: Step,
        frame: Option<&ActorId>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "resume",
            json!({ "resumeLimit": { "type": step.name() }, "frameActorID": frame }),
        )
    }

    pub fn interrupt(&self) {
        self.0.tell("interrupt", json!({ "when": "onNext" }));
    }

    pub fn frames(
        &self,
        start: u32,
        count: u32,
    ) -> impl Future<Output = Result<Vec<FrameForm>>> + Send + 'static + use<> {
        let reply = self.0.field::<Vec<Value>>(
            "frames",
            json!({ "start": start, "count": count }),
            "frames",
        );
        async move {
            Ok(reply
                .await?
                .iter()
                .filter_map(FrameForm::from_value)
                .collect())
        }
    }

    pub fn scopes(
        &self,
        frame: &ActorId,
    ) -> impl Future<Output = Result<Vec<Scope>>> + Send + 'static + use<> {
        let reply =
            Front::new(self.0.client(), frame.clone()).call::<Value>("getEnvironment", json!({}));
        async move { Ok(Scope::chain(Some(&reply.await?))) }
    }

    pub fn skip_breakpoints(
        &self,
        skip: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("skipBreakpoints", json!({ "skip": skip }))
    }

    pub fn event_breakpoints(
        &self,
    ) -> impl Future<Output = Result<Vec<EventBreakpointGroup>>> + Send + 'static + use<> {
        self.0
            .field("getAvailableEventBreakpoints", json!({}), "value")
    }

    pub fn toggle_event_logging(&self, logging: bool) {
        self.0.tell(
            "toggleEventLogging",
            json!({ "logEventBreakpoints": logging }),
        );
    }

    #[must_use]
    pub fn source(&self, actor: &ActorId) -> Source {
        Source::new(self.0.client(), actor.clone())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BreakpointLocation {
    pub url: Option<String>,
    pub source: Option<ActorId>,
    pub line: u32,
    pub column: Option<u32>,
}

impl BreakpointLocation {
    fn to_value(&self) -> Value {
        let mut location = json!({ "line": self.line, "column": self.column });
        match &self.url {
            Some(url) => location["sourceUrl"] = json!(url),
            None => location["sourceId"] = json!(self.source),
        }
        location
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct BreakpointOptions {
    pub condition: Option<String>,
    pub log_value: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BreakpointList(Front);

impl BreakpointList {
    #[must_use]
    pub fn new(front: Front) -> BreakpointList {
        BreakpointList(front)
    }

    pub fn set(
        &self,
        location: &BreakpointLocation,
        options: &BreakpointOptions,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "setBreakpoint",
            json!({
                "location": location.to_value(),
                "options": { "condition": options.condition, "logValue": options.log_value },
            }),
        )
    }

    pub fn remove(
        &self,
        location: &BreakpointLocation,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "removeBreakpoint",
            json!({ "location": location.to_value() }),
        )
    }

    pub fn set_xhr(
        &self,
        path: &str,
        method: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "setXHRBreakpoint",
            json!({ "path": path, "method": method }),
        )
    }

    pub fn remove_xhr(
        &self,
        path: &str,
        method: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "removeXHRBreakpoint",
            json!({ "path": path, "method": method }),
        )
    }

    pub fn set_event_breakpoints(
        &self,
        ids: &[String],
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("setActiveEventBreakpoints", json!({ "ids": ids }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ThreadConfiguration(Front);

impl ThreadConfiguration {
    #[must_use]
    pub fn new(front: Front) -> ThreadConfiguration {
        ThreadConfiguration(front)
    }

    pub fn pause_on_exceptions(
        &self,
        pause: bool,
        ignore_caught: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done(
            "updateConfiguration",
            json!({
                "configuration": {
                    "pauseOnExceptions": pause,
                    "ignoreCaughtExceptions": ignore_caught,
                }
            }),
        )
    }
}
