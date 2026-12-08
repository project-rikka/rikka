mod view;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use browser_devtools::{
    ActorEvent, ActorId, Completions, Console, ConsoleCall, Evaluation, EvaluationResult, Grip,
    PageError, Request, ResourceChange, ResourceKind, StackFrame,
};
use rikka_app::prelude::*;
use serde_json::Value;

use crate::dock::{Dock, ToolboxKey};
use crate::live::Live;
use crate::toolbox::Toolbox;
use crate::widgets::object::{Loading, NodeId, ObjectTree};
use crate::widgets::reps::{self, Mode, Rep};

pub(crate) use view::view;

const MAX_MESSAGES: usize = 10_000;
const HELPERS_URL: &str =
    "https://firefox-source-docs.mozilla.org/devtools-user/web_console/helpers/";
const HISTORY: usize = 1000;
const EAGER_PAUSE: Duration = Duration::from_millis(150);
const EAGER: &str = "rikka-browser-devtools-eager";
const COMPLETE: &str = "rikka-browser-devtools-complete";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Level {
    Error,
    Warning,
    Log,
    Info,
    Debug,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Category {
    Script,
    Css,
    Xhr,
    Request,
    Input,
    Output,
    Navigation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grouping {
    None,
    Start { collapsed: bool },
    End,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Location {
    pub(crate) url: String,
    pub(crate) line: u32,
    pub(crate) column: u32,
    pub(crate) source: Option<ActorId>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Message {
    pub(crate) id: u64,
    pub(crate) level: Level,
    pub(crate) category: Category,
    pub(crate) body: Rep,
    pub(crate) objects: Vec<Grip>,
    pub(crate) location: Option<Location>,
    pub(crate) timestamp: f64,
    pub(crate) repeat: u32,
    pub(crate) stack: Vec<StackFrame>,
    pub(crate) depth: usize,
    pub(crate) grouping: Grouping,
    pub(crate) table: Option<Grip>,
    pub(crate) request: Option<String>,
    pub(crate) doc_url: Option<String>,
}

impl Message {
    fn same_as(&self, other: &Message) -> bool {
        self.level == other.level
            && self.category == other.category
            && self.body == other.body
            && self.location == other.location
            && self.grouping == Grouping::None
            && other.grouping == Grouping::None
            && self.objects.iter().all(|grip| grip.object().is_none())
            && self.request.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Filters {
    pub(crate) errors: bool,
    pub(crate) warnings: bool,
    pub(crate) logs: bool,
    pub(crate) info: bool,
    pub(crate) debug: bool,
    pub(crate) css: bool,
    pub(crate) xhr: bool,
    pub(crate) requests: bool,
}

impl Default for Filters {
    fn default() -> Filters {
        Filters {
            errors: true,
            warnings: true,
            logs: true,
            info: true,
            debug: true,
            css: false,
            xhr: false,
            requests: false,
        }
    }
}

impl Filters {
    pub(crate) fn shows(self, message: &Message) -> bool {
        let level = match message.level {
            Level::Error => self.errors,
            Level::Warning => self.warnings,
            Level::Log => self.logs,
            Level::Info => self.info,
            Level::Debug => self.debug,
        };
        match message.category {
            Category::Css => self.css && level,
            Category::Xhr => self.xhr || (level && message.level == Level::Error),
            Category::Request => self.requests || (level && message.level == Level::Error),
            Category::Input | Category::Output | Category::Navigation => true,
            Category::Script => level,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Shown,
    Eager,
    Watch(u64),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Completion {
    pub(crate) matches: Vec<String>,
    pub(crate) prefix: String,
    pub(crate) at: usize,
}

#[derive(State)]
pub(crate) struct ConsolePanel {
    #[untracked]
    key: Option<ToolboxKey>,
    #[untracked]
    console: Option<Console>,
    #[untracked]
    globals: u32,
    #[untracked]
    input: TextDocument,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    history: Vec<String>,
    #[untracked]
    history_at: Option<usize>,
    #[untracked]
    draft: String,
    #[untracked]
    pending: HashMap<String, Purpose>,
    #[untracked]
    arrived: HashMap<String, EvaluationResult>,
    #[untracked]
    watched: Vec<(u64, EvaluationResult)>,
    #[untracked]
    requests: HashMap<String, (u64, Request)>,
    #[untracked]
    next_id: u64,
    #[untracked]
    depth: usize,
    #[untracked]
    trees: HashMap<u64, ObjectTree>,
    messages: Tracked<Arc<Vec<Arc<Message>>>>,
    filters: Tracked<Filters>,
    trees_revision: Revision,
    collapsed: Tracked<Arc<HashSet<u64>>>,
    stacks: Tracked<Arc<HashSet<u64>>>,
    completion: Tracked<Option<Completion>>,
    eager: Tracked<Option<Rep>>,
    focus: Tracked<u64>,
    filter_revision: Tracked<u64>,
}

impl ConsolePanel {
    pub(crate) fn new() -> ConsolePanel {
        ConsolePanel {
            key: None,
            console: None,
            globals: 0,
            input: TextDocument::new(""),
            filter: TextDocument::new(""),
            history: Vec::new(),
            history_at: None,
            draft: String::new(),
            pending: HashMap::new(),
            arrived: HashMap::new(),
            watched: Vec::new(),
            requests: HashMap::new(),
            next_id: 1,
            depth: 0,
            trees: HashMap::new(),
            messages: Tracked::new(Arc::new(Vec::new())),
            filters: Tracked::new(Filters::default()),
            trees_revision: Revision::new(),
            collapsed: Tracked::new(Arc::new(HashSet::new())),
            stacks: Tracked::new(Arc::new(HashSet::new())),
            completion: Tracked::new(None),
            eager: Tracked::new(None),
            focus: Tracked::new(0),
            filter_revision: Tracked::new(0),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live) {
        self.key = Some(live.key);
        self.console = live.console();
        self.pending.clear();
        self.arrived.clear();
    }

    pub(crate) fn focus_input(&mut self) {
        let next = *self.focus + 1;
        self.focus.set(next);
    }

    fn mint(&mut self) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    fn push(&mut self, mut message: Message) {
        let messages = Arc::make_mut(&mut self.messages);
        if let Some(last) = messages.last_mut()
            && last.same_as(&message)
        {
            Arc::make_mut(last).repeat += 1;
            return;
        }
        message.depth = self.depth;
        match message.grouping {
            Grouping::Start { collapsed } => {
                self.depth += 1;
                if collapsed {
                    Arc::make_mut(&mut self.collapsed).insert(message.id);
                }
            }
            Grouping::End => {
                self.depth = self.depth.saturating_sub(1);
                return;
            }
            Grouping::None => {}
        }
        messages.push(Arc::new(message));
        if messages.len() > MAX_MESSAGES {
            let excess = messages.len() - MAX_MESSAGES;
            let removed: Vec<Arc<Message>> = messages.drain(..excess).collect();
            self.forget(&removed);
        }
    }

    fn forget(&mut self, removed: &[Arc<Message>]) {
        let ids: HashSet<u64> = removed.iter().map(|message| message.id).collect();
        self.trees.retain(|id, _| !ids.contains(id));
        self.requests.retain(|_, (id, _)| !ids.contains(id));
        if self.collapsed.iter().any(|id| ids.contains(id)) {
            Arc::make_mut(&mut self.collapsed).retain(|id| !ids.contains(id));
        }
        if self.stacks.iter().any(|id| ids.contains(id)) {
            Arc::make_mut(&mut self.stacks).retain(|id| !ids.contains(id));
        }
        let Some(console) = &self.console else {
            return;
        };
        for object in removed
            .iter()
            .flat_map(|message| message.objects.iter().filter_map(Grip::object))
        {
            object.front(console.client()).release();
        }
    }

    pub(crate) fn clear(&mut self) {
        let removed = Arc::clone(&self.messages);
        self.forget(&removed);
        self.messages.set(Arc::new(Vec::new()));
        self.trees_revision.changed();
        self.depth = 0;
        if let (Some(console), Some(key)) = (self.console.clone(), self.key) {
            crate::live::run(key, console.clear_cache(), |_, ()| {});
        }
    }

    fn cleared_by_page(&mut self) {
        self.clear();
        let id = self.mint();
        self.push(Message {
            id,
            level: Level::Log,
            category: Category::Output,
            body: plain_rep(tr!("devtools.console.cleared").as_ref()),
            objects: Vec::new(),
            location: None,
            timestamp: 0.0,
            repeat: 1,
            stack: Vec::new(),
            depth: 0,
            grouping: Grouping::None,
            table: None,
            request: None,
            doc_url: None,
        });
    }

    pub(crate) fn resources(&mut self, change: &ResourceChange, persist: bool) {
        match change {
            ResourceChange::Available(ResourceKind::ConsoleMessage, messages) => {
                for message in messages {
                    self.console_call(ConsoleCall::from_resource(message));
                }
            }
            ResourceChange::Available(
                ResourceKind::ErrorMessage | ResourceKind::CssMessage,
                errors,
            ) => {
                let css = matches!(
                    change,
                    ResourceChange::Available(ResourceKind::CssMessage, _)
                );
                for error in errors {
                    self.page_error(PageError::from_resource(error), css);
                }
            }
            ResourceChange::Available(ResourceKind::PlatformMessage, messages) => {
                for message in messages {
                    let text = message
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_owned();
                    let id = self.mint();
                    self.push(simple(id, Level::Log, Category::Script, plain_rep(&text)));
                }
            }
            ResourceChange::Available(ResourceKind::DocumentEvent, events) => {
                for event in events {
                    if event.get("name").and_then(Value::as_str) == Some("will-navigate")
                        && event.get("isFrameSwitching").and_then(Value::as_bool) != Some(true)
                    {
                        let url = event
                            .get("newURI")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_owned();
                        self.navigated(&url, persist);
                    }
                }
            }
            ResourceChange::Available(ResourceKind::NetworkEvent, requests) => {
                for request in requests.iter().filter_map(Request::from_resource) {
                    self.request(&request);
                }
            }
            ResourceChange::Updated(ResourceKind::NetworkEvent, updates) => {
                for update in updates {
                    self.request_updated(&update.resource_id, &update.updates);
                }
            }
            _ => {}
        }
    }

    fn navigated(&mut self, url: &str, persist: bool) {
        if !persist {
            self.messages.set(Arc::new(Vec::new()));
            self.trees.clear();
            self.trees_revision.changed();
            self.requests.clear();
            self.collapsed.set(Arc::new(HashSet::new()));
            self.stacks.set(Arc::new(HashSet::new()));
            self.depth = 0;
            return;
        }
        let id = self.mint();
        let mut message = simple(
            id,
            Level::Info,
            Category::Navigation,
            plain_rep(tr!("devtools.console.navigated", url = url).as_ref()),
        );
        message.location = None;
        self.push(message);
    }

    fn console_call(&mut self, call: ConsoleCall) {
        let level = match call.level.as_str() {
            "error" | "assert" => Level::Error,
            "warn" => Level::Warning,
            "info" => Level::Info,
            "debug" | "trace" => Level::Debug,
            _ => Level::Log,
        };
        if call.level == "clear" {
            self.cleared_by_page();
            return;
        }
        let id = self.mint();
        let grouping = match call.level.as_str() {
            "group" => Grouping::Start { collapsed: false },
            "groupCollapsed" => Grouping::Start { collapsed: true },
            "groupEnd" => Grouping::End,
            _ => Grouping::None,
        };
        let body = match call.level.as_str() {
            "count" | "countReset" => {
                let counter = call.counter.clone();
                let label = counter
                    .as_ref()
                    .map(|counter| counter.label.clone())
                    .unwrap_or_default();
                let count = counter.and_then(|counter| counter.count).unwrap_or(0);
                plain_rep(&format!("{label}: {count}"))
            }
            "time" | "timeEnd" | "timeLog" => match &call.timer {
                Some(timer) => match (&timer.error, timer.duration) {
                    (Some(error), _) => plain_rep(&format!("{}: {error}", timer.name)),
                    (None, Some(duration)) => {
                        let mut rep = plain_rep(&format!("{}: {duration}ms", timer.name));
                        if call.level == "timeEnd" {
                            rep = plain_rep(&format!(
                                "{}: {duration}ms - {}",
                                timer.name,
                                tr!("devtools.console.timer-ended")
                            ));
                        }
                        let extra =
                            reps::join_arguments(call.arguments.get(1..).unwrap_or_default());
                        reps::concat(rep, extra)
                    }
                    (None, None) => plain_rep(&format!(
                        "{}: {}",
                        timer.name,
                        tr!("devtools.console.timer-started")
                    )),
                },
                None => reps::join_arguments(&call.arguments),
            },
            "assert" => reps::concat(
                plain_rep(&format!("{} ", tr!("devtools.console.assertion-failed"))),
                reps::join_arguments(&call.arguments),
            ),
            "trace" => reps::concat(
                plain_rep("console.trace() "),
                reps::join_arguments(&call.arguments),
            ),
            "group" | "groupCollapsed" if call.arguments.is_empty() => plain_rep("console.group"),
            _ => reps::join_arguments(&call.arguments),
        };
        let table = (call.level == "table")
            .then(|| call.arguments.first().cloned())
            .flatten();
        let stack = match call.level.as_str() {
            "trace" | "error" | "assert" => call.stacktrace.clone(),
            _ => Vec::new(),
        };
        let objects = call
            .arguments
            .iter()
            .filter(|grip| grip.is_expandable())
            .cloned()
            .collect();
        self.push(Message {
            id,
            level,
            category: Category::Script,
            body,
            objects,
            location: (!call.filename.is_empty()).then(|| Location {
                url: call.filename.clone(),
                line: call.line,
                column: call.column,
                source: call.source_id.clone(),
            }),
            timestamp: call.timestamp,
            repeat: 1,
            stack,
            depth: 0,
            grouping,
            table,
            request: None,
            doc_url: None,
        });
        if call.level == "trace" {
            Arc::make_mut(&mut self.stacks).insert(id);
        }
    }

    fn page_error(&mut self, error: PageError, css: bool) {
        let level = match (error.error, error.warning) {
            (true, _) => Level::Error,
            (false, true) => Level::Warning,
            _ => Level::Info,
        };
        let id = self.mint();
        let mut body = Rep::default();
        let mut text = String::new();
        if error.is_promise_rejection {
            text.push_str(tr!("devtools.console.uncaught-promise").as_ref());
            text.push(' ');
        }
        text.push_str(error.message.initial());
        if let Some(selectors) = &error.css_selectors {
            text.push_str(&format!("  ({selectors})"));
        }
        body = reps::concat(body, plain_rep(&text));
        let objects = error
            .exception
            .iter()
            .filter(|grip| grip.is_expandable())
            .cloned()
            .collect();
        self.push(Message {
            id,
            level,
            category: match css {
                true => Category::Css,
                false => Category::Script,
            },
            body,
            objects,
            location: (!error.source_name.is_empty()).then(|| Location {
                url: error.source_name.clone(),
                line: error.line,
                column: error.column,
                source: error.source_id.clone(),
            }),
            timestamp: error.timestamp,
            repeat: 1,
            stack: error.stacktrace.clone(),
            depth: 0,
            grouping: Grouping::None,
            table: None,
            request: None,
            doc_url: error.doc_url.clone(),
        });
    }

    fn request(&mut self, request: &Request) {
        let id = self.mint();
        let category = match request.is_xhr {
            true => Category::Xhr,
            false => Category::Request,
        };
        let (level, text) = request_summary(request);
        let mut message = simple(id, level, category, plain_rep(&text));
        message.request = Some(request.id.clone());
        message.timestamp = request.started;
        self.requests
            .insert(request.id.clone(), (id, request.clone()));
        self.push(message);
    }

    fn request_updated(&mut self, resource: &str, updates: &Value) {
        let Some((id, request)) = self.requests.get_mut(resource) else {
            return;
        };
        request.apply(updates);
        let id = *id;
        let (level, text) = request_summary(request);
        let Some(at) = self.messages.iter().rposition(|message| message.id == id) else {
            return;
        };
        if self.messages[at].body.text() == text && self.messages[at].level == level {
            return;
        }
        let message = Arc::make_mut(&mut Arc::make_mut(&mut self.messages)[at]);
        message.level = level;
        message.body = plain_rep(&text);
    }

    pub(crate) fn event(&mut self, event: &ActorEvent) -> bool {
        let Some(console) = &self.console else {
            return false;
        };
        if *console.actor() != event.actor || event.kind != "evaluationResult" {
            return false;
        }
        let result = EvaluationResult::from_packet(&event.packet);
        match self.pending.remove(&result.result_id) {
            Some(purpose) => self.settle(purpose, result),
            None => {
                self.arrived.insert(result.result_id.clone(), result);
            }
        }
        true
    }

    fn answered(&mut self, result_id: String, purpose: Purpose) {
        match self.arrived.remove(&result_id) {
            Some(result) => self.settle(purpose, result),
            None => {
                self.pending.insert(result_id, purpose);
            }
        }
    }

    fn settle(&mut self, purpose: Purpose, result: EvaluationResult) {
        match purpose {
            Purpose::Shown => self.evaluated(result),
            Purpose::Watch(watch) => self.watched.push((watch, result)),
            Purpose::Eager => {
                let preview = match (&result.exception, &result.helper) {
                    (None, None) if !matches!(result.result, Grip::Undefined) => {
                        Some(reps::render(&result.result, Mode::Short))
                    }
                    _ => None,
                };
                self.eager.set(preview);
            }
        }
    }

    fn evaluated(&mut self, result: EvaluationResult) {
        if let Some(helper) = result.helper.clone()
            && self.helper(&helper)
        {
            return;
        }
        let id = self.mint();
        let (level, body, objects) = match &result.exception {
            Some(exception) => {
                let text = result
                    .exception_message
                    .clone()
                    .unwrap_or_else(|| reps::render(exception, Mode::Short).text().to_owned());
                let prefix = match result.await_rejected {
                    true => tr!("devtools.console.uncaught-promise").to_string(),
                    false => tr!("devtools.console.uncaught").to_string(),
                };
                (
                    Level::Error,
                    plain_rep(&format!("{prefix} {text}")),
                    expandable(exception),
                )
            }
            None => (
                Level::Log,
                reps::render(&result.result, Mode::Long),
                expandable(&result.result),
            ),
        };
        let mut message = simple(id, level, Category::Output, body);
        message.objects = objects;
        message.stack = result.exception_stack.clone();
        message.doc_url = result.doc_url.clone();
        message.timestamp = result.timestamp;
        self.push(message);
    }

    fn helper(&mut self, helper: &Value) -> bool {
        let kind = helper
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default();
        match kind {
            "clearOutput" => {
                self.clear();
                true
            }
            "clearHistory" => {
                self.history.clear();
                true
            }
            "copyValueToClipboard" => {
                if let Some(value) = helper.get("value").and_then(Value::as_str) {
                    rikka_ui::clipboard::set_text(value);
                }
                true
            }
            "help" => {
                let id = self.mint();
                let mut message = simple(
                    id,
                    Level::Info,
                    Category::Output,
                    plain_rep(tr!("devtools.console.helpers").as_ref()),
                );
                message.doc_url = Some(HELPERS_URL.to_owned());
                self.push(message);
                true
            }
            "error" => {
                let id = self.mint();
                let message = helper
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                self.push(simple(
                    id,
                    Level::Error,
                    Category::Output,
                    plain_rep(&message),
                ));
                true
            }
            _ => false,
        }
    }

    pub(crate) fn evaluate_input(
        &mut self,
        live: &Live,
        selected: Option<ActorId>,
        frame: Option<ActorId>,
    ) {
        let text = self.input.text();
        if text.trim().is_empty() {
            return;
        }
        if self.history.last() != Some(&text) {
            self.history.push(text.clone());
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
        }
        self.history_at = None;
        self.input.reset("");
        self.completion.set(None);
        self.eager.set(None);
        self.evaluate_text(live, &text, selected, frame);
    }

    pub(crate) fn evaluate_text(
        &mut self,
        live: &Live,
        text: &str,
        selected: Option<ActorId>,
        frame: Option<ActorId>,
    ) {
        self.evaluate(
            live,
            Evaluation {
                text: text.to_owned(),
                frame,
                selected_node: selected,
                selected_object: None,
                inner_window_id: live.target.inner_window_id,
                eager: false,
            },
        );
    }

    fn evaluate(&mut self, live: &Live, evaluation: Evaluation) {
        let Some(console) = self.console.clone() else {
            return;
        };
        let id = self.mint();
        self.push(simple(
            id,
            Level::Log,
            Category::Input,
            plain_rep(&evaluation.text),
        ));
        live.run(
            console.evaluate(&evaluation),
            |toolbox: &mut Toolbox, result_id: String| {
                toolbox.console.answered(result_id, Purpose::Shown);
            },
        );
    }

    pub(crate) fn watch(&mut self, live: &Live, watch: u64, text: &str, frame: Option<ActorId>) {
        let Some(console) = self.console.clone() else {
            return;
        };
        let evaluation = Evaluation {
            text: text.to_owned(),
            frame,
            inner_window_id: live.target.inner_window_id,
            eager: true,
            ..Evaluation::default()
        };
        live.run(
            console.evaluate(&evaluation),
            move |toolbox: &mut Toolbox, result_id: String| {
                toolbox.console.answered(result_id, Purpose::Watch(watch));
                toolbox.deliver_watched();
            },
        );
    }

    pub(crate) fn take_watched(&mut self) -> Vec<(u64, EvaluationResult)> {
        std::mem::take(&mut self.watched)
    }

    pub(crate) fn store_global(&mut self, live: &Live, object: &ActorId) {
        let name = format!("temp{}", self.globals);
        self.globals += 1;
        self.evaluate(
            live,
            Evaluation {
                text: format!("{name} = _self"),
                selected_object: Some(object.clone()),
                inner_window_id: live.target.inner_window_id,
                ..Evaluation::default()
            },
        );
    }

    pub(crate) fn input_changed(
        &mut self,
        live: &Live,
        selected: Option<ActorId>,
        frame: Option<ActorId>,
    ) {
        self.history_at = None;
        let text = self.input.text();
        let Some(console) = self.console.clone() else {
            return;
        };
        if text.trim().is_empty() {
            self.completion.set(None);
            self.eager.set(None);
            cancel(EAGER);
            cancel(COMPLETE);
            return;
        }
        let cursor = self.input.caret();
        let key = live.key;
        let complete = console.complete(&text, cursor, frame.as_ref(), selected.as_ref());
        spawn_keyed(
            COMPLETE,
            complete,
            move |dock: &mut Dock, found: browser_devtools::Result<Completions>| {
                let (Some(toolbox), Ok(found)) = (dock.toolbox_mut(key), found) else {
                    return;
                };
                let prefix = found.match_prop.clone().unwrap_or_default();
                let matches: Vec<String> = found
                    .matches
                    .into_iter()
                    .filter(|candidate| *candidate != prefix)
                    .take(200)
                    .collect();
                toolbox
                    .console
                    .completion
                    .set((!matches.is_empty()).then_some(Completion {
                        matches,
                        prefix,
                        at: 0,
                    }));
            },
        );
        let evaluation = Evaluation {
            text,
            frame,
            selected_node: selected,
            selected_object: None,
            inner_window_id: live.target.inner_window_id,
            eager: true,
        };
        after_keyed(EAGER, EAGER_PAUSE, move |dock: &mut Dock| {
            let Some(toolbox) = dock.toolbox_mut(key) else {
                return;
            };
            let Some(console) = toolbox.console.console.clone() else {
                return;
            };
            spawn_keyed(
                (EAGER, 1),
                console.evaluate(&evaluation),
                move |dock: &mut Dock, result: browser_devtools::Result<String>| {
                    let (Some(toolbox), Ok(result)) = (dock.toolbox_mut(key), result) else {
                        return;
                    };
                    toolbox.console.answered(result, Purpose::Eager);
                },
            );
        });
    }

    pub(crate) fn accept_completion(&mut self) -> bool {
        let Some(completion) = (*self.completion).clone() else {
            return false;
        };
        let Some(chosen) = completion.matches.get(completion.at) else {
            return false;
        };
        let caret = self.input.caret();
        let start = caret.saturating_sub(completion.prefix.len());
        self.input.replace(start..caret, chosen);
        self.completion.set(None);
        true
    }

    pub(crate) fn move_completion(&mut self, forward: bool) -> bool {
        let Some(mut completion) = (*self.completion).clone() else {
            return false;
        };
        let count = completion.matches.len();
        completion.at = match forward {
            true => (completion.at + 1) % count,
            false => (completion.at + count - 1) % count,
        };
        self.completion.set(Some(completion));
        true
    }

    pub(crate) fn dismiss_completion(&mut self) -> bool {
        let shown = self.completion.is_some();
        self.completion.set(None);
        shown
    }

    pub(crate) fn walk_history(&mut self, back: bool) -> bool {
        if self.history.is_empty() {
            return false;
        }
        let next = match (self.history_at, back) {
            (None, true) => {
                self.draft = self.input.text();
                Some(self.history.len() - 1)
            }
            (None, false) => return false,
            (Some(0), true) => Some(0),
            (Some(at), true) => Some(at - 1),
            (Some(at), false) if at + 1 < self.history.len() => Some(at + 1),
            (Some(_), false) => None,
        };
        self.history_at = next;
        let text = match next {
            Some(at) => self.history[at].clone(),
            None => std::mem::take(&mut self.draft),
        };
        self.input.reset(&text);
        let end = self.input.len();
        self.input.select(end, end);
        true
    }

    pub(crate) fn filters(&self) -> Filters {
        *self.filters
    }

    pub(crate) fn set_filters(&mut self, change: impl FnOnce(&mut Filters)) {
        let mut filters = *self.filters;
        change(&mut filters);
        self.filters.set(filters);
    }

    pub(crate) fn filter_changed(&mut self) {
        let next = *self.filter_revision + 1;
        self.filter_revision.set(next);
    }

    pub(crate) fn toggle_group(&mut self, id: u64) {
        let collapsed = Arc::make_mut(&mut self.collapsed);
        if !collapsed.remove(&id) {
            collapsed.insert(id);
        }
    }

    pub(crate) fn toggle_stack(&mut self, id: u64) {
        let stacks = Arc::make_mut(&mut self.stacks);
        if !stacks.remove(&id) {
            stacks.insert(id);
        }
    }

    pub(crate) fn toggle_object(&mut self, live: &Live, message: u64, node: Option<NodeId>) {
        let client = live.client().clone();
        let loading: Vec<(NodeId, Loading)> = match node {
            None => {
                if self.trees.remove(&message).is_some() {
                    self.trees_revision.changed();
                    return;
                }
                let Some(found) = self
                    .messages
                    .iter()
                    .find(|candidate| candidate.id == message)
                else {
                    return;
                };
                let roots = found
                    .objects
                    .iter()
                    .cloned()
                    .map(|grip| (String::new(), grip));
                let mut tree = ObjectTree::new(roots);
                let loading = tree.expand_all_roots(&client);
                self.trees.insert(message, tree);
                loading
            }
            Some(node) => {
                let Some(tree) = self.trees.get_mut(&message) else {
                    return;
                };
                tree.toggle(node, &client).into_iter().collect()
            }
        };
        self.trees_revision.changed();
        for (node, future) in loading {
            live.settle(future, move |toolbox: &mut Toolbox, children| {
                if let Some(tree) = toolbox.console.trees.get_mut(&message) {
                    tree.settle(node, children);
                    toolbox.console.trees_revision.changed();
                }
            });
        }
    }

    pub(crate) fn tree(&self, message: u64) -> Option<&ObjectTree> {
        self.trees_revision.read();
        self.trees.get(&message)
    }

    pub(crate) fn visible(&self) -> Vec<Arc<Message>> {
        let filters = *self.filters;
        let text = self.filter.text().to_lowercase();
        let _ = *self.filter_revision;
        let collapsed = Arc::clone(&self.collapsed);
        let mut hidden_below: Option<usize> = None;
        let mut visible = Vec::new();
        for message in self.messages.iter() {
            if let Some(depth) = hidden_below {
                if message.depth > depth {
                    continue;
                }
                hidden_below = None;
            }
            if let Grouping::Start { .. } = message.grouping
                && collapsed.contains(&message.id)
            {
                hidden_below = Some(message.depth);
            }
            if !filters.shows(message) {
                continue;
            }
            if !text.is_empty() && !message.body.text().to_lowercase().contains(&text) {
                continue;
            }
            visible.push(Arc::clone(message));
        }
        visible
    }
}

fn simple(id: u64, level: Level, category: Category, body: Rep) -> Message {
    Message {
        id,
        level,
        category,
        body,
        objects: Vec::new(),
        location: None,
        timestamp: 0.0,
        repeat: 1,
        stack: Vec::new(),
        depth: 0,
        grouping: Grouping::None,
        table: None,
        request: None,
        doc_url: None,
    }
}

fn request_summary(request: &Request) -> (Level, String) {
    let mut details = Vec::new();
    if let Some(status) = &request.status {
        details.push(status.clone());
    }
    if let Some(time) = request.total_time {
        details.push(format!("{}ms", time.round() as i64));
    }
    let mut text = format!("{} {}", request.method, request.url);
    if !details.is_empty() {
        text.push_str(&format!(" [{}]", details.join(" ")));
    }
    let failed = request
        .status
        .as_deref()
        .and_then(|status| status.parse::<u16>().ok())
        .is_some_and(|code| code >= 400);
    let level = match failed {
        true => Level::Error,
        false => Level::Log,
    };
    (level, text)
}

fn plain_rep(text: &str) -> Rep {
    reps::render_argument(&Grip::String(browser_devtools::LongString::Short(
        text.to_owned(),
    )))
}

fn expandable(grip: &Grip) -> Vec<Grip> {
    match grip.is_expandable() {
        true => vec![grip.clone()],
        false => Vec::new(),
    }
}
