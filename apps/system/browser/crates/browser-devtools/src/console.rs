use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::error::Result;
use crate::front::{Front, LongString};
use crate::grip::Grip;

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackFrame {
    #[serde(default)]
    pub filename: String,
    #[serde(default)]
    pub line_number: u32,
    #[serde(default)]
    pub column_number: u32,
    #[serde(default)]
    pub function_name: Option<String>,
    #[serde(default)]
    pub source_id: Option<ActorId>,
    #[serde(default)]
    pub async_cause: Option<String>,
}

fn frames(value: Option<&Value>) -> Vec<StackFrame> {
    value
        .and_then(|frames| serde_json::from_value(frames.clone()).ok())
        .unwrap_or_default()
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

fn number(value: &Value, name: &str) -> f64 {
    value.get(name).and_then(Value::as_f64).unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub label: String,
    pub count: Option<u64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Timer {
    pub name: String,
    pub duration: Option<f64>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConsoleCall {
    pub level: String,
    pub arguments: Vec<Grip>,
    pub filename: String,
    pub line: u32,
    pub column: u32,
    pub source_id: Option<ActorId>,
    pub timestamp: f64,
    pub counter: Option<Counter>,
    pub timer: Option<Timer>,
    pub stacktrace: Vec<StackFrame>,
    pub styles: Vec<String>,
    pub prefix: Option<String>,
    pub inner_window_id: Option<u64>,
}

impl ConsoleCall {
    #[must_use]
    pub fn from_resource(value: &Value) -> ConsoleCall {
        let message = value
            .get("message")
            .filter(|message| message.is_object())
            .unwrap_or(value);
        ConsoleCall {
            level: text(message, "level").unwrap_or_else(|| "log".to_owned()),
            arguments: message
                .get("arguments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(Grip::from_value)
                .collect(),
            filename: text(message, "filename").unwrap_or_default(),
            line: number(message, "lineNumber") as u32,
            column: number(message, "columnNumber") as u32,
            source_id: text(message, "sourceId").map(|id| ActorId::from(id.as_str())),
            timestamp: number(message, "timeStamp"),
            counter: message.get("counter").map(|counter| Counter {
                label: text(counter, "label").unwrap_or_default(),
                count: counter.get("count").and_then(Value::as_u64),
            }),
            timer: message.get("timer").map(|timer| Timer {
                name: text(timer, "name").unwrap_or_default(),
                duration: timer.get("duration").and_then(Value::as_f64),
                error: text(timer, "error"),
            }),
            stacktrace: frames(message.get("stacktrace")),
            styles: message
                .get("styles")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|style| style.as_str().unwrap_or_default().to_owned())
                .collect(),
            prefix: text(message, "prefix"),
            inner_window_id: message.get("innerWindowID").and_then(Value::as_u64),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub message: String,
    pub frame: Option<StackFrame>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PageError {
    pub message: LongString,
    pub name: Option<String>,
    pub doc_url: Option<String>,
    pub source_name: String,
    pub source_id: Option<ActorId>,
    pub line: u32,
    pub column: u32,
    pub category: String,
    pub timestamp: f64,
    pub warning: bool,
    pub error: bool,
    pub info: bool,
    pub stacktrace: Vec<StackFrame>,
    pub notes: Vec<Note>,
    pub exception: Option<Grip>,
    pub is_promise_rejection: bool,
    pub css_selectors: Option<String>,
}

impl PageError {
    #[must_use]
    pub fn from_resource(value: &Value) -> PageError {
        let error = value.get("pageError").unwrap_or(value);
        let flag = |name: &str| error.get(name).and_then(Value::as_bool).unwrap_or_default();
        PageError {
            message: error
                .get("errorMessage")
                .and_then(LongString::from_value)
                .unwrap_or_default(),
            name: text(error, "errorMessageName"),
            doc_url: text(error, "exceptionDocURL"),
            source_name: text(error, "sourceName").unwrap_or_default(),
            source_id: text(error, "sourceId").map(|id| ActorId::from(id.as_str())),
            line: number(error, "lineNumber") as u32,
            column: number(error, "columnNumber") as u32,
            category: text(error, "category").unwrap_or_default(),
            timestamp: number(error, "timeStamp"),
            warning: flag("warning"),
            error: flag("error"),
            info: flag("info"),
            stacktrace: frames(error.get("stacktrace")),
            notes: error
                .get("notes")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .map(|note| Note {
                    message: text(note, "messageBody").unwrap_or_default(),
                    frame: note
                        .get("frame")
                        .and_then(|frame| serde_json::from_value(frame.clone()).ok()),
                })
                .collect(),
            exception: error
                .get("exception")
                .filter(|_| flag("hasException"))
                .map(Grip::from_value),
            is_promise_rejection: flag("isPromiseRejection"),
            css_selectors: text(value, "cssSelectors"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EvaluationResult {
    pub result_id: String,
    pub input: String,
    pub result: Grip,
    pub exception: Option<Grip>,
    pub exception_message: Option<String>,
    pub exception_stack: Vec<StackFrame>,
    pub error_name: Option<String>,
    pub doc_url: Option<String>,
    pub helper: Option<Value>,
    pub notes: Option<String>,
    pub timestamp: f64,
    pub await_rejected: bool,
}

impl EvaluationResult {
    #[must_use]
    pub fn from_packet(packet: &Value) -> EvaluationResult {
        let has_exception = packet
            .get("hasException")
            .and_then(Value::as_bool)
            .unwrap_or_default();
        EvaluationResult {
            result_id: text(packet, "resultID").unwrap_or_default(),
            input: text(packet, "input").unwrap_or_default(),
            result: packet
                .get("result")
                .map_or(Grip::Undefined, Grip::from_value),
            exception: packet
                .get("exception")
                .filter(|_| has_exception)
                .map(Grip::from_value),
            exception_message: text(packet, "exceptionMessage"),
            exception_stack: frames(packet.get("exceptionStack")),
            error_name: text(packet, "errorMessageName"),
            doc_url: text(packet, "exceptionDocURL"),
            helper: packet
                .get("helperResult")
                .filter(|helper| !helper.is_null())
                .cloned(),
            notes: text(packet, "notes"),
            timestamp: number(packet, "timestamp"),
            await_rejected: packet
                .get("topLevelAwaitRejected")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Evaluation {
    pub text: String,
    pub frame: Option<ActorId>,
    pub selected_node: Option<ActorId>,
    pub selected_object: Option<ActorId>,
    pub inner_window_id: Option<u64>,
    pub eager: bool,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Completions {
    #[serde(default)]
    pub matches: Vec<String>,
    #[serde(default)]
    pub match_prop: Option<String>,
    #[serde(default)]
    pub is_element_access: bool,
    #[serde(default)]
    pub is_unsafe_getter: bool,
    #[serde(default)]
    pub getter_path: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Console(Front);

impl Console {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> Console {
        Console(Front::new(client, actor))
    }

    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    #[must_use]
    pub fn client(&self) -> &Client {
        self.0.client()
    }

    pub fn evaluate(
        &self,
        evaluation: &Evaluation,
    ) -> impl Future<Output = Result<String>> + Send + 'static + use<> {
        self.0.field(
            "evaluateJSAsync",
            json!({
                "text": evaluation.text,
                "frameActor": evaluation.frame,
                "selectedNodeActor": evaluation.selected_node,
                "selectedObjectActor": evaluation.selected_object,
                "innerWindowID": evaluation.inner_window_id,
                "eager": evaluation.eager,
                "disableBreaks": evaluation.eager,
                "mapped": null,
            }),
            "resultID",
        )
    }

    pub fn complete(
        &self,
        text: &str,
        cursor: usize,
        frame: Option<&ActorId>,
        selected_node: Option<&ActorId>,
    ) -> impl Future<Output = Result<Completions>> + Send + 'static + use<> {
        self.0.call(
            "autocomplete",
            json!({
                "text": text,
                "cursor": cursor,
                "frameActor": frame,
                "selectedNodeActor": selected_node,
                "authorizedEvaluations": [],
                "expressionVars": null,
            }),
        )
    }

    pub fn clear_cache(&self) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("clearMessagesCacheAsync", json!({}))
    }
}
