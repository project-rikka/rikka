use std::collections::HashMap;
use std::sync::{Arc, Weak};

use rikka_sync::Mutex;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::cdp::{Cdp, Occurrence, channel};
use crate::error::{Error, Result};
use crate::session::content::{BINDING, UserContent, World};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageSource {
    pub uri: String,
    pub mime_type: String,
    pub text: String,
}

#[derive(Debug)]
pub struct ScriptMessage {
    pub name: String,
    pub body: Value,
    pub frame_uri: String,
    pub top_frame: bool,
    pub reply: Option<ScriptReply>,
}

#[derive(Debug)]
pub struct ScriptReply {
    cdp: Weak<Cdp>,
    session: String,
    context: i64,
    id: u64,
}

impl ScriptReply {
    pub fn send(self, value: Value) {
        self.settle(&format!("{}, {value}", self.id));
    }

    pub fn fail(self, message: impl Into<String>) {
        self.settle(&format!("{}, null, {}", self.id, json!(message.into())));
    }

    fn settle(&self, arguments: &str) {
        if let Some(cdp) = self.cdp.upgrade() {
            cdp.call(
                Some(&self.session),
                "Runtime.evaluate",
                json!({
                    "expression": format!("rikka.settle({arguments})"),
                    "contextId": self.context,
                }),
                |outcome| {
                    if let Err(error) = outcome {
                        tracing::debug!(%error, "page left before its answer");
                    }
                },
            );
        }
    }
}

type Queued = Box<dyn FnOnce(&Cdp, &str) + Send>;

enum Attachment {
    Unknown,
    Detached(String),
    Attaching { target: String, queued: Vec<Queued> },
    Attached { target: String, session: String },
}

struct State {
    attachment: Attachment,
    waiting: Vec<Queued>,
    content: UserContent,
    user_agent: Option<String>,
    installed: HashMap<String, Vec<Value>>,
}

pub(crate) struct Scripts {
    cdp: Arc<Cdp>,
    weak: Weak<Scripts>,
    state: Mutex<State>,
}

impl std::fmt::Debug for Scripts {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Scripts").finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct BindingCalled {
    name: String,
    payload: String,
    execution_context_id: i64,
}

#[derive(Deserialize)]
struct Posted {
    name: String,
    id: u64,
    body: Value,
    url: String,
    top: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SessionNamed {
    session_id: String,
}

impl Scripts {
    pub(crate) fn new(cdp: &Arc<Cdp>, user_agent: Option<String>) -> Arc<Scripts> {
        Arc::new_cyclic(|weak| Scripts {
            cdp: Arc::clone(cdp),
            weak: weak.clone(),
            state: Mutex::new(State {
                attachment: Attachment::Unknown,
                waiting: Vec::new(),
                content: UserContent::default(),
                user_agent,
                installed: HashMap::new(),
            }),
        })
    }

    pub(crate) fn content(&self) -> UserContent {
        self.state.lock().content.clone()
    }

    pub(crate) fn is_needed(&self) -> bool {
        let state = self.state.lock();
        !state.content.is_empty() || state.user_agent.is_some()
    }

    pub(crate) fn owns(&self, session: &str) -> bool {
        let state = self.state.lock();
        state.installed.contains_key(session)
            || matches!(&state.attachment, Attachment::Attached { session: ours, .. } if ours == session)
    }

    pub(crate) fn opened(&self, target: String, ready: impl FnOnce() + Send + 'static) {
        let waiting = {
            let mut state = self.state.lock();
            state.attachment = Attachment::Detached(target);
            std::mem::take(&mut state.waiting)
        };
        match self.is_needed() {
            true => self.with(Box::new(move |cdp, session| {
                cdp.call(
                    Some(session),
                    "Runtime.getIsolateId",
                    json!({}),
                    move |_| ready(),
                );
            })),
            false => ready(),
        }
        for queued in waiting {
            self.with(queued);
        }
    }

    pub(crate) fn set_content(&self, content: UserContent) {
        let (before, sessions, unattached) = {
            let mut state = self.state.lock();
            let before = std::mem::replace(&mut state.content, content.clone());
            let sessions: Vec<String> = state.installed.keys().cloned().collect();
            let unattached = matches!(state.attachment, Attachment::Detached(_));
            (before, sessions, unattached)
        };
        if before == content {
            return;
        }
        if unattached {
            self.with(Box::new(|_, _| {}));
        }
        for session in sessions {
            let removed = {
                let mut state = self.state.lock();
                state
                    .installed
                    .get_mut(&session)
                    .map(std::mem::take)
                    .unwrap_or_default()
            };
            for identifier in removed {
                self.forget(&session, &identifier);
            }
            for injection in before.withdrawn_styles(&content) {
                let forgetting = self.weak.clone();
                let ours = session.clone();
                self.cdp.call(
                    Some(&session),
                    "Page.addScriptToEvaluateOnNewDocument",
                    injected(&injection.source, &injection.world, true),
                    move |outcome| {
                        if let (Ok(added), Some(scripts)) = (outcome, forgetting.upgrade()) {
                            scripts.forget(&ours, &added["identifier"]);
                        }
                    },
                );
            }
            self.install(&session, &content, false);
        }
    }

    fn forget(&self, session: &str, identifier: &Value) {
        self.cdp.call(
            Some(session),
            "Page.removeScriptToEvaluateOnNewDocument",
            json!({ "identifier": identifier }),
            settled("remove a page script"),
        );
    }

    fn install(&self, session: &str, content: &UserContent, immediately: bool) {
        for world in content.worlds() {
            let mut binding = json!({ "name": BINDING });
            if let Some(name) = world.name() {
                binding["executionContextName"] = name.into();
            }
            self.cdp.call(
                Some(session),
                "Runtime.addBinding",
                binding,
                settled("listen to a page"),
            );
        }
        for injection in content.injections() {
            let recording = self.weak.clone();
            let ours = session.to_owned();
            self.cdp.call(
                Some(session),
                "Page.addScriptToEvaluateOnNewDocument",
                injected(
                    &injection.source,
                    &injection.world,
                    immediately || injection.live,
                ),
                move |outcome| match outcome {
                    Ok(added) => {
                        if let Some(scripts) = recording.upgrade()
                            && let Some(installed) = scripts.state.lock().installed.get_mut(&ours)
                        {
                            installed.push(added["identifier"].clone());
                        }
                    }
                    Err(error) => tracing::warn!(%error, "failed to add a page script"),
                },
            );
        }
    }

    fn prepare(&self, session: &str) {
        let (content, user_agent) = {
            let mut state = self.state.lock();
            state.installed.insert(session.to_owned(), Vec::new());
            (state.content.clone(), state.user_agent.clone())
        };
        self.cdp.call(
            Some(session),
            "Page.enable",
            json!({}),
            settled("watch a page"),
        );
        self.cdp.call(
            Some(session),
            "Target.setAutoAttach",
            json!({
                "autoAttach": true,
                "waitForDebuggerOnStart": true,
                "flatten": true,
                "filter": [{ "type": "iframe" }],
            }),
            settled("follow a page's frames"),
        );
        if let Some(user_agent) = user_agent {
            self.cdp.call(
                Some(session),
                "Emulation.setUserAgentOverride",
                json!({ "userAgent": user_agent }),
                settled("set the user agent"),
            );
        }
        self.install(session, &content, true);
    }

    fn with(&self, queued: Queued) {
        let (target, session) = {
            let mut state = self.state.lock();
            match &mut state.attachment {
                Attachment::Unknown => {
                    state.waiting.push(queued);
                    return;
                }
                Attachment::Attaching {
                    queued: waiting, ..
                } => {
                    waiting.push(queued);
                    return;
                }
                Attachment::Attached { session, .. } => (None, Some((session.clone(), queued))),
                Attachment::Detached(target) => {
                    let target = std::mem::take(target);
                    state.attachment = Attachment::Attaching {
                        target: target.clone(),
                        queued: vec![queued],
                    };
                    (Some(target), None)
                }
            }
        };
        if let Some((session, queued)) = session {
            queued(&self.cdp, &session);
        }
        let Some(target) = target else {
            return;
        };
        let attached = self.weak.clone();
        self.cdp.call(
            None,
            "Target.attachToTarget",
            json!({ "targetId": target, "flatten": true }),
            move |outcome| {
                if let Some(scripts) = attached.upgrade() {
                    scripts.attached(outcome);
                }
            },
        );
    }

    fn attached(&self, outcome: Result<Value>) {
        let session = outcome.and_then(|attached| {
            attached["sessionId"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| Error::Malformed("no session of the page".to_owned()))
        });
        let session = match session {
            Ok(session) => session,
            Err(error) => {
                tracing::warn!(%error, "failed to reach a page");
                let mut state = self.state.lock();
                let attachment = std::mem::replace(&mut state.attachment, Attachment::Unknown);
                if let Attachment::Attaching { target, queued } = attachment {
                    state.attachment = Attachment::Detached(target);
                    drop(state);
                    drop(queued);
                }
                return;
            }
        };
        self.prepare(&session);
        let queued = {
            let mut state = self.state.lock();
            match std::mem::replace(&mut state.attachment, Attachment::Unknown) {
                Attachment::Attaching { target, queued } => {
                    state.attachment = Attachment::Attached {
                        target,
                        session: session.clone(),
                    };
                    queued
                }
                other => {
                    state.attachment = other;
                    Vec::new()
                }
            }
        };
        for queued in queued {
            queued(&self.cdp, &session);
        }
    }

    pub(crate) async fn ask(&self, method: &'static str, params: Value) -> Result<Value> {
        let (sender, asked) = channel();
        self.with(Box::new(move |cdp, session| {
            cdp.call(Some(session), method, params, move |outcome| {
                if sender.send(outcome).is_err() {
                    tracing::trace!("page call abandoned by its caller");
                }
            });
        }));
        asked.await
    }

    pub(crate) async fn evaluate(&self, expression: String, world: &World) -> Result<Value> {
        let mut params = json!({
            "expression": expression,
            "awaitPromise": true,
            "returnByValue": true,
        });
        if let Some(name) = world.name() {
            self.ask("Page.enable", json!({})).await?;
            let target = match &self.state.lock().attachment {
                Attachment::Attached { target, .. } => target.clone(),
                _ => return Err(Error::Closed),
            };
            let created = self
                .ask(
                    "Page.createIsolatedWorld",
                    json!({ "frameId": target, "worldName": name }),
                )
                .await?;
            params["contextId"] = created["executionContextId"].clone();
        }
        let mut answer = self.ask("Runtime.evaluate", params).await?;
        if let Some(exception) = answer.get("exceptionDetails") {
            let text = exception["exception"]["description"]
                .as_str()
                .or(exception["text"].as_str())
                .unwrap_or("exception");
            return Err(Error::Rejected(text.to_owned()));
        }
        Ok(answer["result"]["value"].take())
    }

    pub(crate) async fn source(&self) -> Result<PageSource> {
        self.ask("Page.enable", json!({})).await?;
        let mut tree = self.ask("Page.getResourceTree", json!({})).await?;
        let frame = tree["frameTree"]["frame"].take();
        let mut content = self
            .ask(
                "Page.getResourceContent",
                json!({ "frameId": frame["id"], "url": frame["url"] }),
            )
            .await?;
        let text = |value: &mut Value| match value.take() {
            Value::String(text) => Ok(text),
            other => Err(Error::Malformed(other.to_string())),
        };
        if content["base64Encoded"] == true {
            return Err(Error::Malformed("the page is not text".to_owned()));
        }
        let [mut uri, mut mime_type] = [frame["url"].clone(), frame["mimeType"].clone()];
        Ok(PageSource {
            uri: text(&mut uri)?,
            mime_type: text(&mut mime_type)?,
            text: text(&mut content["content"])?,
        })
    }

    pub(crate) async fn call(
        &self,
        body: String,
        arguments: Map<String, Value>,
        world: &World,
    ) -> Result<Value> {
        let names: Vec<&str> = arguments.keys().map(String::as_str).collect();
        let values: Vec<String> = arguments.values().map(Value::to_string).collect();
        let expression = format!(
            "(async ({}) => {{\n{body}\n}})({})",
            names.join(", "),
            values.join(", ")
        );
        self.evaluate(expression, world).await
    }

    pub(crate) fn occurred(&self, occurrence: Occurrence) -> Option<ScriptMessage> {
        let session = occurrence.session?;
        match occurrence.method.as_str() {
            "Target.attachedToTarget" => {
                let child: SessionNamed = serde_json::from_value(occurrence.params).ok()?;
                self.prepare(&child.session_id);
                self.cdp.call(
                    Some(&child.session_id),
                    "Runtime.runIfWaitingForDebugger",
                    json!({}),
                    settled("let a frame run"),
                );
                None
            }
            "Target.detachedFromTarget" => {
                let child: SessionNamed = serde_json::from_value(occurrence.params).ok()?;
                self.state.lock().installed.remove(&child.session_id);
                None
            }
            "Runtime.bindingCalled" => {
                let called: BindingCalled = serde_json::from_value(occurrence.params).ok()?;
                if called.name != BINDING {
                    return None;
                }
                let posted: Posted = serde_json::from_str(&called.payload)
                    .inspect_err(|error| tracing::debug!(%error, "malformed page message"))
                    .ok()?;
                Some(ScriptMessage {
                    name: posted.name,
                    body: posted.body,
                    frame_uri: posted.url,
                    top_frame: posted.top,
                    reply: (posted.id > 0).then(|| ScriptReply {
                        cdp: Arc::downgrade(&self.cdp),
                        session,
                        context: called.execution_context_id,
                        id: posted.id,
                    }),
                })
            }
            _ => None,
        }
    }
}

fn injected(source: &str, world: &World, immediately: bool) -> Value {
    let mut params = json!({ "source": source, "runImmediately": immediately });
    if let Some(name) = world.name() {
        params["worldName"] = name.into();
    }
    params
}

fn settled(what: &'static str) -> impl FnOnce(Result<Value>) + Send + 'static {
    move |outcome| {
        if let Err(error) = outcome {
            tracing::debug!(%error, "failed to {what}");
        }
    }
}
