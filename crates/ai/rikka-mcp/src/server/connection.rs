use rikka_sync::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_tool::{Advance, Progress};
use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio::io::AsyncRead;
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::protocol::{
    CacheScope, CallToolParams, Capability, DiscoverResult, ErrorObject, InitializeParams,
    InitializeResult, ListenParams, Message, NotificationFilter, ProgressParams, RequestId,
    Revision, ServerCapabilities, meta, method,
};
use crate::server::Tools;
use crate::stream::{MessageReader, Outbox, Received};

const LASTING: Duration = Duration::from_secs(60 * 60);
const RUNNING_AT_MOST: usize = 64;
const PROGRESS_SPACING: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Era {
    Modern,
    Legacy,
}

#[derive(Debug)]
struct Legacy {
    initialized: bool,
}

#[derive(Debug, Default)]
struct State {
    legacy: Option<Legacy>,
    running: HashMap<RequestId, AbortHandle>,
    listening: HashMap<RequestId, NotificationFilter>,
}

pub(super) struct Connection {
    tools: Arc<dyn Tools>,
    outbox: Outbox,
    changing: bool,
    state: Mutex<State>,
}

impl Connection {
    pub(super) async fn serve<R: AsyncRead + Unpin>(
        tools: Arc<dyn Tools>,
        reader: R,
        outbox: Outbox,
    ) -> std::io::Result<()> {
        let changes = tools.changes();
        let connection = Arc::new(Connection {
            tools,
            outbox,
            changing: changes.is_some(),
            state: Mutex::default(),
        });
        let watching = changes.map(|changes| tokio::spawn(Arc::clone(&connection).watch(changes)));

        let mut reader = MessageReader::new(reader);
        let read = loop {
            match reader.next().await {
                Ok(Some(Received::Message(message))) => connection.handle(message),
                Ok(Some(Received::Malformed(error))) => {
                    connection.outbox.post(&Message::Response {
                        id: None,
                        outcome: Err(error),
                    })
                }
                Ok(None) => break Ok(()),
                Err(error) => break Err(error),
            }
        };

        if let Some(watching) = watching {
            watching.abort();
        }
        connection.stop();
        read
    }

    fn handle(self: &Arc<Self>, message: Message) {
        match message {
            Message::Request { id, method, params } => self.request(id, &method, params),
            Message::Notification { method, params } => self.notified(&method, params.as_ref()),
            Message::Response { .. } => tracing::debug!("ignoring an answer from an MCP client"),
        }
    }

    fn request(self: &Arc<Self>, id: RequestId, method: &str, params: Option<Value>) {
        let modern = meta::protocol_version(params.as_ref()).is_some();
        match method {
            method::INITIALIZE => return self.initialize(id, params),
            method::PING if !modern => return self.answer(id, Era::Legacy, Map::new(), None),
            _ => {}
        }
        let era = match self.era(params.as_ref()) {
            Ok(era) => era,
            Err(error) => return self.refuse(id, error),
        };
        match (method, era) {
            (method::SERVER_DISCOVER, Era::Modern) => self.discover(id),
            (method::TOOLS_LIST, era) => self.list(id, era),
            (method::TOOLS_CALL, era) => self.call(id, era, params),
            (method::SUBSCRIPTIONS_LISTEN, Era::Modern) => self.listen(id, params),
            (unknown, _) => self.refuse(id, ErrorObject::method_not_found(unknown)),
        }
    }

    fn era(&self, params: Option<&Value>) -> Result<Era, ErrorObject> {
        match meta::protocol_version(params) {
            Some(requested) => {
                if !Revision::parse(requested).is_some_and(Revision::is_modern) {
                    return Err(ErrorObject::unsupported_version(
                        requested,
                        &Revision::NEWEST_FIRST,
                    ));
                }
                let declares = meta::of(params)
                    .and_then(|meta| meta.get(meta::CLIENT_CAPABILITIES))
                    .is_some_and(Value::is_object);
                match declares {
                    true => Ok(Era::Modern),
                    false => Err(ErrorObject::invalid_params(format!(
                        "_meta lacks {}",
                        meta::CLIENT_CAPABILITIES
                    ))),
                }
            }
            None if self.state.lock().legacy.is_some() => Ok(Era::Legacy),
            None => Err(ErrorObject::invalid_params(format!(
                "_meta lacks {}; this server speaks {} on every request, or {} and earlier after initialize",
                meta::PROTOCOL_VERSION,
                Revision::LATEST,
                Revision::LATEST_LEGACY
            ))),
        }
    }

    fn initialize(&self, id: RequestId, params: Option<Value>) {
        let requested = params.map(serde_json::from_value::<InitializeParams>);
        let requested = match requested {
            Some(Ok(requested)) => requested,
            Some(Err(error)) => return self.refuse(id, ErrorObject::invalid_params(error)),
            None => {
                return self.refuse(id, ErrorObject::invalid_params("initialize needs params"));
            }
        };
        let revision = Revision::parse(&requested.protocol_version)
            .filter(|revision| !revision.is_modern())
            .unwrap_or(Revision::LATEST_LEGACY);
        self.state.lock().legacy = Some(Legacy { initialized: false });
        let result = InitializeResult {
            protocol_version: revision.as_str().to_owned(),
            capabilities: self.capabilities(),
            server_info: Some(self.tools.implementation()),
            instructions: self.tools.instructions(),
        };
        self.answer(id, Era::Legacy, object(&result), None);
    }

    fn discover(&self, id: RequestId) {
        let result = DiscoverResult {
            supported_versions: Revision::NEWEST_FIRST
                .iter()
                .map(|revision| revision.as_str().to_owned())
                .collect(),
            capabilities: self.capabilities(),
            instructions: self.tools.instructions(),
            meta: None,
            ttl_ms: None,
            cache_scope: None,
        };
        self.answer(id, Era::Modern, object(&result), Some(LASTING));
    }

    fn list(&self, id: RequestId, era: Era) {
        let mut result = Map::new();
        result.insert("tools".to_owned(), json!(self.tools.list()));
        let fresh = match self.changing {
            true => Duration::ZERO,
            false => LASTING,
        };
        self.answer(id, era, result, Some(fresh));
    }

    fn following(self: &Arc<Self>, id: &RequestId, params: Option<&Value>) -> Progress {
        let Some(token) = meta::progress_token(params) else {
            return Progress::unfollowed();
        };
        let connection = Arc::downgrade(self);
        let id = id.clone();
        let reported: Mutex<Option<(Instant, f64)>> = Mutex::default();
        Progress::new(move |advance: Advance| {
            let Some(connection) = connection.upgrade() else {
                return;
            };
            let mut reported = reported.lock();
            let due = reported
                .is_none_or(|(at, done)| advance.done > done && at.elapsed() >= PROGRESS_SPACING);
            if !due || !connection.state.lock().running.contains_key(&id) {
                return;
            }
            *reported = Some((Instant::now(), advance.done));
            connection.outbox.post(&Message::notification(
                method::PROGRESS,
                Some(json!(ProgressParams {
                    progress_token: token.clone(),
                    progress: advance.done,
                    total: advance.total,
                    message: advance.message,
                })),
            ));
        })
    }

    fn call(self: &Arc<Self>, id: RequestId, era: Era, params: Option<Value>) {
        let progress = self.following(&id, params.as_ref());
        let params = match params.map(serde_json::from_value::<CallToolParams>) {
            Some(Ok(params)) => params,
            Some(Err(error)) => return self.refuse(id, ErrorObject::invalid_params(error)),
            None => return self.refuse(id, ErrorObject::invalid_params("tools/call needs a name")),
        };
        let arguments = params.arguments.unwrap_or_default();
        let started = match self.tools.call(&params.name, arguments, progress) {
            Ok(started) => started,
            Err(error) => return self.refuse(id, error),
        };

        let mut state = self.state.lock();
        if state.running.contains_key(&id) {
            drop(state);
            return self.refuse(id, ErrorObject::invalid_request("the request id is in use"));
        }
        if state.running.len() >= RUNNING_AT_MOST {
            drop(state);
            return self.refuse(
                id,
                ErrorObject::internal(format!("{RUNNING_AT_MOST} calls are already running")),
            );
        }
        let connection = Arc::clone(self);
        let key = id.clone();
        let task = tokio::spawn(async move {
            let result = started.await;
            let finished = connection.state.lock().running.remove(&key).is_some();
            if finished {
                connection.answer(key, era, object(&result), None);
            }
        });
        state.running.insert(id, task.abort_handle());
    }

    fn listen(&self, id: RequestId, params: Option<Value>) {
        let requested = params
            .and_then(|params| serde_json::from_value::<ListenParams>(params).ok())
            .unwrap_or_default()
            .notifications;
        let agreed = NotificationFilter {
            tools_list_changed: requested.tools_list_changed && self.changing,
            ..NotificationFilter::default()
        };
        self.state
            .lock()
            .listening
            .insert(id.clone(), agreed.clone());
        self.outbox.post(&Message::notification(
            method::SUBSCRIPTIONS_ACKNOWLEDGED,
            Some(json!({
                meta::KEY: { meta::SUBSCRIPTION_ID: id },
                "notifications": agreed,
            })),
        ));
    }

    fn notified(&self, method: &str, params: Option<&Value>) {
        match method {
            method::INITIALIZED => {
                if let Some(legacy) = self.state.lock().legacy.as_mut() {
                    legacy.initialized = true;
                }
            }
            method::CANCELLED => {
                let Some(id) = params
                    .and_then(|params| params.get("requestId"))
                    .and_then(|id| serde_json::from_value::<RequestId>(id.clone()).ok())
                else {
                    return;
                };
                let mut state = self.state.lock();
                if let Some(task) = state.running.remove(&id) {
                    task.abort();
                }
                state.listening.remove(&id);
            }
            other => tracing::debug!("an MCP client notifies of {other}, which is not followed"),
        }
    }

    async fn watch(self: Arc<Self>, mut changes: watch::Receiver<()>) {
        while changes.changed().await.is_ok() {
            self.announce();
        }
    }

    fn announce(&self) {
        let state = self.state.lock();
        if state
            .legacy
            .as_ref()
            .is_some_and(|legacy| legacy.initialized)
        {
            self.outbox
                .post(&Message::notification(method::TOOLS_LIST_CHANGED, None));
        }
        for (id, filter) in &state.listening {
            if filter.tools_list_changed {
                self.outbox.post(&Message::notification(
                    method::TOOLS_LIST_CHANGED,
                    Some(json!({ meta::KEY: { meta::SUBSCRIPTION_ID: id } })),
                ));
            }
        }
    }

    fn stop(&self) {
        let mut state = self.state.lock();
        for (_, task) in state.running.drain() {
            task.abort();
        }
        state.listening.clear();
    }

    fn capabilities(&self) -> ServerCapabilities {
        ServerCapabilities {
            tools: Some(Capability::listing(self.changing)),
            ..ServerCapabilities::default()
        }
    }

    fn answer(
        &self,
        id: RequestId,
        era: Era,
        mut result: Map<String, Value>,
        fresh: Option<Duration>,
    ) {
        if era == Era::Modern {
            result.insert("resultType".to_owned(), json!("complete"));
            if let Some(fresh) = fresh {
                let milliseconds = u64::try_from(fresh.as_millis()).unwrap_or(u64::MAX);
                result.insert("ttlMs".to_owned(), json!(milliseconds));
                result.insert("cacheScope".to_owned(), json!(CacheScope::Public));
            }
            let info = json!(self.tools.implementation());
            let mut meta = match result.remove(meta::KEY) {
                Some(Value::Object(meta)) => meta,
                _ => Map::new(),
            };
            meta.insert(meta::SERVER_INFO.to_owned(), info);
            result.insert(meta::KEY.to_owned(), Value::Object(meta));
        }
        self.outbox
            .post(&Message::answer(id, Ok(Value::Object(result))));
    }

    fn refuse(&self, id: RequestId, error: ErrorObject) {
        self.outbox.post(&Message::answer(id, Err(error)));
    }
}

fn object(value: &impl Serialize) -> Map<String, Value> {
    match serde_json::to_value(value) {
        Ok(Value::Object(object)) => object,
        Ok(_) | Err(_) => Map::new(),
    }
}
