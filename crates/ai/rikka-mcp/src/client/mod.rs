mod failure;
mod link;
mod stream_link;

use rikka_sync::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use rikka_tool::{Advance, Progress};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::{mpsc, oneshot};

use crate::protocol::{
    CallToolParams, CallToolResult, ClientCapabilities, DiscoverResult, ErrorObject,
    Implementation, InitializeParams, InitializeResult, Listable, ListenParams, Message,
    NotificationFilter, Page, ProgressParams, RequestId, Revision, ServerCapabilities,
    UNSUPPORTED_PROTOCOL_VERSION, meta, method,
};

pub use failure::Failure;
pub use link::{Arrival, Arrivals, Link, LinkError, Sending, arrivals};
pub use stream_link::StreamLink;

const ABANDONED: &str = "the client stopped waiting";
const RESULT_TYPE: &str = "resultType";
const COMPLETE: &str = "complete";
const INPUT_REQUIRED: &str = "input_required";

const RELISTEN_FIRST: Duration = Duration::from_secs(1);
const RELISTEN_CEILING: Duration = Duration::from_secs(60);
const LISTEN_SETTLED: Duration = Duration::from_secs(60);

pub type Notes = mpsc::UnboundedReceiver<Notification>;

#[derive(Debug)]
pub struct Notification {
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Clone, Debug)]
pub struct Greeting {
    pub revision: Revision,
    pub capabilities: ServerCapabilities,
    pub server_info: Option<Implementation>,
    pub instructions: Option<String>,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
}

#[derive(Clone)]
pub struct WeakClient {
    inner: Weak<Inner>,
}

type Answering = oneshot::Sender<Result<Value, Failure>>;

struct Inner {
    link: Box<dyn Link>,
    identity: Implementation,
    waiting: Mutex<HashMap<RequestId, Answering>>,
    following: Mutex<HashMap<RequestId, Progress>>,
    closed: AtomicBool,
    next_id: AtomicI64,
    era: Mutex<Option<Era>>,
    runtime: Handle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Era {
    Modern(Revision),
    Legacy(Revision),
}

impl Client {
    pub fn open(link: impl Link, arrivals: Arrivals, identity: Implementation) -> (Client, Notes) {
        let inner = Arc::new(Inner {
            link: Box::new(link),
            identity,
            waiting: Mutex::default(),
            following: Mutex::default(),
            closed: AtomicBool::new(false),
            next_id: AtomicI64::new(1),
            era: Mutex::new(None),
            runtime: Handle::current(),
        });
        let (noting, notes) = mpsc::unbounded_channel();
        tokio::spawn(dispatch(Arc::downgrade(&inner), arrivals, noting));
        (Client { inner }, notes)
    }

    #[must_use]
    pub fn downgrade(&self) -> WeakClient {
        WeakClient {
            inner: Arc::downgrade(&self.inner),
        }
    }

    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    #[must_use]
    pub fn revision(&self) -> Option<Revision> {
        self.inner.era.lock().map(|era| match era {
            Era::Modern(revision) | Era::Legacy(revision) => revision,
        })
    }

    pub async fn negotiate(&self, probing: Duration) -> Result<Greeting, Failure> {
        let probed = tokio::time::timeout(probing, self.discover_as(Revision::LATEST, false)).await;
        match probed {
            Ok(Ok(greeting)) => Ok(greeting),
            Ok(Err(Failure::Refused(error))) if error.code == UNSUPPORTED_PROTOCOL_VERSION => {
                let offered = error.supported_versions();
                match Revision::newest_modern(offered.iter().map(String::as_str)) {
                    Some(revision) => self.discover_as(revision, true).await,
                    None => self.initialize().await,
                }
            }
            Ok(Err(Failure::Refused(error))) if error.is_modern() => Err(Failure::Refused(error)),
            Ok(Err(Failure::Closed)) => Err(Failure::Closed),
            Ok(Err(failure)) => {
                tracing::debug!(
                    "the server answers no server/discover ({failure}), so it speaks an initialize revision"
                );
                self.initialize().await
            }
            Err(_) => {
                tracing::debug!(
                    "the server left server/discover unanswered, so it speaks an initialize revision"
                );
                self.initialize().await
            }
        }
    }

    pub async fn discover(&self) -> Result<Greeting, Failure> {
        self.discover_as(Revision::LATEST, true).await
    }

    pub async fn request<R: DeserializeOwned>(
        &self,
        method: &str,
        params: impl Serialize,
    ) -> Result<R, Failure> {
        let modern = match *self.inner.era.lock() {
            Some(Era::Modern(revision)) => Some(revision),
            _ => None,
        };
        self.ask(method, params, modern, true).await
    }

    pub async fn page<T: Listable>(&self, cursor: Option<&str>) -> Result<Page<T>, Failure> {
        let params = cursor.map(|cursor| json!({ "cursor": cursor }));
        let result: Value = self.request(T::METHOD, params).await?;
        Page::from_result(result).map_err(Failure::Unexpected)
    }

    pub async fn list_all<T: Listable>(&self) -> Result<Vec<T>, Failure> {
        let mut items = Vec::new();
        let mut cursor = None;
        loop {
            let page = self.page::<T>(cursor.as_deref()).await?;
            items.extend(page.items);
            cursor = page.next_cursor;
            if cursor.is_none() {
                return Ok(items);
            }
        }
    }

    pub async fn call_tool(
        &self,
        name: impl Into<String>,
        input: Value,
    ) -> Result<CallToolResult, Failure> {
        self.call_tool_reporting(name, input, Progress::unfollowed())
            .await
    }

    /// Calls a tool and passes the server's progress notes on to `progress`.
    pub async fn call_tool_reporting(
        &self,
        name: impl Into<String>,
        input: Value,
        progress: Progress,
    ) -> Result<CallToolResult, Failure> {
        let arguments = match input {
            Value::Object(arguments) => Some(arguments),
            Value::Null => None,
            other => return Err(Failure::NotAnObject(other)),
        };
        let params = CallToolParams {
            name: name.into(),
            arguments,
        };
        if !progress.is_followed() {
            return self.request(method::TOOLS_CALL, params).await;
        }
        let token = self.inner.next_request();
        let params = serde_json::to_value(params).map_err(LinkError::Encode)?;
        let params = meta::with_entries(Some(params), [(meta::PROGRESS_TOKEN, json!(token))]);
        self.inner.following.lock().insert(token.clone(), progress);
        let _followed = Followed {
            inner: &self.inner,
            token,
        };
        self.request(method::TOOLS_CALL, params).await
    }

    pub fn follow(&self, filter: NotificationFilter) {
        let era = *self.inner.era.lock();
        match era {
            Some(Era::Legacy(_)) => self.inner.link.listen(),
            Some(Era::Modern(revision)) if !filter.is_empty() => {
                self.inner
                    .runtime
                    .spawn(listening(Arc::downgrade(&self.inner), revision, filter));
            }
            _ => {}
        }
    }

    async fn discover_as(&self, revision: Revision, cancels: bool) -> Result<Greeting, Failure> {
        let result: DiscoverResult = self
            .ask(
                method::SERVER_DISCOVER,
                Value::Null,
                Some(revision),
                cancels,
            )
            .await?;
        let offered: Vec<&str> = result
            .supported_versions
            .iter()
            .map(String::as_str)
            .collect();
        let chosen = match offered.contains(&revision.as_str()) {
            true => revision,
            false => Revision::newest_modern(offered.iter().copied())
                .ok_or_else(|| Failure::Unsupported(result.supported_versions.clone()))?,
        };
        self.settle(Era::Modern(chosen), chosen);
        Ok(Greeting {
            revision: chosen,
            server_info: result.server_info(),
            capabilities: result.capabilities,
            instructions: result.instructions,
        })
    }

    async fn initialize(&self) -> Result<Greeting, Failure> {
        let params = InitializeParams {
            protocol_version: Revision::LATEST_LEGACY.as_str().to_owned(),
            capabilities: ClientCapabilities::default(),
            client_info: self.inner.identity.clone(),
        };
        let result: InitializeResult = self.ask(method::INITIALIZE, params, None, false).await?;
        let revision = match Revision::parse(&result.protocol_version) {
            Some(revision) if !revision.is_modern() => revision,
            _ => {
                tracing::warn!(
                    "an MCP server speaks the unknown protocol revision {}",
                    result.protocol_version
                );
                Revision::LATEST_LEGACY
            }
        };
        self.settle(Era::Legacy(revision), revision);
        self.inner
            .link
            .send(&Message::notification(method::INITIALIZED, None))
            .await?;
        Ok(Greeting {
            revision,
            capabilities: result.capabilities,
            server_info: result.server_info,
            instructions: result.instructions,
        })
    }

    fn settle(&self, era: Era, revision: Revision) {
        *self.inner.era.lock() = Some(era);
        self.inner.link.negotiated(revision);
    }

    async fn ask<R: DeserializeOwned>(
        &self,
        method: &str,
        params: impl Serialize,
        modern: Option<Revision>,
        cancels: bool,
    ) -> Result<R, Failure> {
        let params = self.inner.prepared(params, modern)?;
        let id = self.inner.next_request();
        let (answering, answered) = oneshot::channel();
        self.inner.waiting.lock().insert(id.clone(), answering);
        let mut asked = Asked {
            inner: &self.inner,
            id: id.clone(),
            cancels: false,
        };
        if self.inner.closed.load(Ordering::Acquire) {
            return Err(Failure::Closed);
        }

        self.inner
            .link
            .send(&Message::request(id, method, params))
            .await?;
        asked.cancels = cancels;
        let outcome = answered.await;
        asked.cancels = false;

        let result = outcome.map_err(|_| Failure::Closed)??;
        serde_json::from_value(completed(result)?).map_err(Failure::Unexpected)
    }
}

impl WeakClient {
    #[must_use]
    pub fn upgrade(&self) -> Option<Client> {
        self.inner.upgrade().map(|inner| Client { inner })
    }
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Client")
            .field("revision", &self.revision())
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for WeakClient {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("WeakClient").finish_non_exhaustive()
    }
}

struct Asked<'a> {
    inner: &'a Arc<Inner>,
    id: RequestId,
    cancels: bool,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.inner.waiting.lock().remove(&self.id);
        if !self.cancels {
            return;
        }

        let inner = Arc::clone(self.inner);
        let id = self.id.clone();
        self.inner.runtime.spawn(async move {
            if let Err(error) = inner.link.cancel(&id, ABANDONED).await {
                tracing::debug!("failed to cancel a request: {error}");
            }
        });
    }
}

struct Followed<'a> {
    inner: &'a Inner,
    token: RequestId,
}

impl Drop for Followed<'_> {
    fn drop(&mut self) {
        self.inner.following.lock().remove(&self.token);
    }
}

impl Inner {
    fn advanced(&self, params: Option<Value>) {
        let Some(Ok(params)) = params.map(serde_json::from_value::<ProgressParams>) else {
            return tracing::debug!("an MCP server sent a malformed progress note");
        };
        let progress = self.following.lock().get(&params.progress_token).cloned();
        if let Some(progress) = progress {
            progress.report(Advance {
                done: params.progress,
                total: params.total,
                message: params.message,
            });
        }
    }

    fn next_request(&self) -> RequestId {
        RequestId::Number(self.next_id.fetch_add(1, Ordering::Relaxed))
    }

    fn prepared(
        &self,
        params: impl Serialize,
        modern: Option<Revision>,
    ) -> Result<Option<Value>, Failure> {
        let params = match serde_json::to_value(params).map_err(LinkError::Encode)? {
            Value::Null => None,
            params => Some(params),
        };
        let Some(revision) = modern else {
            return Ok(params);
        };
        let identity = serde_json::to_value(&self.identity).map_err(LinkError::Encode)?;
        Ok(Some(meta::with_entries(
            params,
            [
                (meta::PROTOCOL_VERSION, json!(revision.as_str())),
                (meta::CLIENT_INFO, identity),
                (meta::CLIENT_CAPABILITIES, json!({})),
            ],
        )))
    }

    fn settle(&self, request: &RequestId, outcome: Result<Value, Failure>) {
        let answering = self.waiting.lock().remove(request);
        if let Some(answering) = answering {
            let _ = answering.send(outcome);
        }
    }

    fn answer(self: &Arc<Self>, id: RequestId, method: &str) {
        let outcome = match method {
            method::PING => Ok(json!({})),
            unknown => Err(ErrorObject::method_not_found(unknown)),
        };
        let inner = Arc::clone(self);
        tokio::spawn(async move {
            if let Err(error) = inner.link.send(&Message::answer(id, outcome)).await {
                tracing::debug!("failed to answer an MCP server: {error}");
            }
        });
    }

    fn close(&self) {
        self.closed.store(true, Ordering::Release);
        self.waiting.lock().clear();
    }
}

fn completed(result: Value) -> Result<Value, Failure> {
    match result.get(RESULT_TYPE).and_then(Value::as_str) {
        None | Some(COMPLETE) => Ok(result),
        Some(INPUT_REQUIRED) => Err(Failure::InputRequired),
        Some(other) => Err(Failure::UnknownResult(other.to_owned())),
    }
}

async fn dispatch(
    inner: Weak<Inner>,
    mut arrivals: Arrivals,
    noting: mpsc::UnboundedSender<Notification>,
) {
    while let Some(arrival) = arrivals.recv().await {
        let Some(inner) = inner.upgrade() else {
            return;
        };
        match arrival {
            Arrival::Message(Message::Response {
                id: Some(id),
                outcome,
            }) => inner.settle(&id, outcome.map_err(Failure::Refused)),
            Arrival::Message(Message::Response { id: None, outcome }) => {
                tracing::debug!("an MCP server answered no request in particular: {outcome:?}");
            }
            Arrival::Message(Message::Request { id, method, .. }) => inner.answer(id, &method),
            Arrival::Message(Message::Notification { method, params })
                if method == method::PROGRESS =>
            {
                inner.advanced(params);
            }
            Arrival::Message(Message::Notification { method, params }) => {
                let _ = noting.send(Notification { method, params });
            }
            Arrival::Lost { request, reason } => inner.settle(&request, Err(Failure::Lost(reason))),
        }
    }
    if let Some(inner) = inner.upgrade() {
        inner.close();
    }
}

async fn listening(inner: Weak<Inner>, revision: Revision, filter: NotificationFilter) {
    let mut pause = RELISTEN_FIRST;
    loop {
        let started = Instant::now();
        match listened(&inner, revision, &filter).await {
            None | Some(Err(Failure::Closed)) => return,
            Some(Err(Failure::Refused(error))) if error.is_method_not_found() => {
                tracing::debug!("the MCP server offers no subscriptions");
                return;
            }
            Some(Ok(_)) => {}
            Some(Err(failure)) => tracing::debug!("listening to an MCP server stopped: {failure}"),
        }
        let open = inner
            .upgrade()
            .is_some_and(|live| !live.closed.load(Ordering::Acquire));
        if !open {
            return;
        }
        if started.elapsed() >= LISTEN_SETTLED {
            pause = RELISTEN_FIRST;
        }
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(RELISTEN_CEILING);
    }
}

async fn listened(
    inner: &Weak<Inner>,
    revision: Revision,
    filter: &NotificationFilter,
) -> Option<Result<Value, Failure>> {
    let live = inner.upgrade()?;
    let listen = ListenParams {
        notifications: filter.clone(),
    };
    let params = match live.prepared(listen, Some(revision)) {
        Ok(params) => params,
        Err(failure) => return Some(Err(failure)),
    };
    let id = live.next_request();
    let (answering, answered) = oneshot::channel();
    live.waiting.lock().insert(id.clone(), answering);
    let request = Message::request(id.clone(), method::SUBSCRIPTIONS_LISTEN, params);
    if let Err(error) = live.link.send(&request).await {
        live.waiting.lock().remove(&id);
        return Some(Err(error.into()));
    }
    drop(live);
    answered.await.ok()
}
