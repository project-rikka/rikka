use rikka_sync::Mutex;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use rikka_mcp::protocol::{ErrorObject, Message, RequestId, Revision, header_value, meta, method};
use rikka_mcp::{Arrival, Arrivals, Link, LinkError, Sending, arrivals};
use rikka_net::{
    CancelToken, Client, HeaderMap, Method, RequestBuilder, Response, StatusCode, Url, header,
};
use rikka_oauth::Challenge;
use serde_json::{Value, json};
use tokio::runtime::Handle;
use tokio::sync::mpsc;
use tokio::task::AbortHandle;

use crate::client::event_stream::{self, Resumption};
use crate::client::param_headers::ParamHeaders;
use crate::credentials::{Signing, SigningError};

const SESSION_ID: &str = "mcp-session-id";
const PROTOCOL_VERSION: &str = "mcp-protocol-version";
const MCP_METHOD: &str = "mcp-method";
const MCP_NAME: &str = "mcp-name";
const LAST_EVENT_ID: &str = "last-event-id";
const JSON: &str = "application/json";
const EVENT_STREAM: &str = "text/event-stream";
const ANSWERS: &str = "application/json, text/event-stream";

const CONNECTING: Duration = Duration::from_secs(30);
const RENEWING: Duration = Duration::from_secs(60);
const CLOSING: Duration = Duration::from_secs(5);

#[derive(Debug, thiserror::Error)]
pub(crate) enum HttpError {
    #[error(transparent)]
    Http(#[from] rikka_net::Error),

    #[error("the server wants a sign-in")]
    Unauthorized { challenge: Option<String> },

    #[error(transparent)]
    Signing(#[from] SigningError),

    #[error("the server no longer knows this session")]
    SessionExpired,

    #[error("the server answered with {0}, which is neither JSON nor an event stream")]
    ContentType(String),

    #[error("the server answered with something that is no message")]
    Malformed(#[source] serde_json::Error),

    #[error("the server refused the request with {0}")]
    Refused(StatusCode),
}

pub(crate) struct HttpLink {
    shared: Arc<Shared>,
    runtime: Handle,
}

pub(super) struct Shared {
    http: Client,
    url: Url,
    headers: HeaderMap,
    signing: Option<Signing>,
    arriving: mpsc::Sender<Arrival>,
    state: Mutex<State>,
    renewing: tokio::sync::Mutex<()>,
    cancel: CancelToken,
    param_headers: ParamHeaders,
}

#[derive(Default)]
struct State {
    attached: Attached,
    greeting: Option<Message>,
    listeners: u64,
    streams: HashMap<RequestId, AbortHandle>,
    modern: bool,
}

#[derive(Clone, Default, PartialEq, Eq)]
struct Attached {
    session: Option<String>,
    revision: Option<String>,
}

enum Checked {
    Passed(Response),
    Refused(ErrorObject),
}

impl HttpLink {
    pub(crate) fn open(
        url: &str,
        headers: HeaderMap,
        signing: Option<Signing>,
    ) -> Result<(HttpLink, Arrivals), HttpError> {
        let url = Url::parse(url)
            .map_err(|error| rikka_net::Error::InvalidUrl(format!("\"{url}\": {error}")))?;
        let http = Client::builder()
            .connect_timeout(CONNECTING)
            .cookies(false)
            .build()?;
        let (arriving, arrivals) = arrivals();

        let link = HttpLink {
            shared: Arc::new(Shared {
                http,
                url,
                headers,
                signing,
                arriving,
                state: Mutex::default(),
                renewing: tokio::sync::Mutex::default(),
                cancel: CancelToken::new(),
                param_headers: ParamHeaders::default(),
            }),
            runtime: Handle::current(),
        };
        Ok((link, arrivals))
    }

    pub(crate) fn param_headers(&self) -> ParamHeaders {
        self.shared.param_headers.clone()
    }

    async fn sent(&self, message: &Message) -> Result<(), HttpError> {
        if let Some(revision) = modern_revision(message) {
            return self.shared.deliver_modern(message, revision).await;
        }

        let greeting = message.is_request(method::INITIALIZE);
        if greeting {
            let mut state = self.shared.state.lock();
            state.attached = Attached::default();
            state.greeting = Some(message.clone());
        }

        let attached = self.shared.attached();
        match self.shared.deliver(message, &attached).await {
            Err(HttpError::SessionExpired) if !greeting => {
                let renewing = Arc::clone(&self.shared).renew(attached);
                self.runtime
                    .spawn(async move { tokio::time::timeout(RENEWING, renewing).await })
                    .await
                    .map_err(|_| HttpError::SessionExpired)?
                    .map_err(|_| HttpError::SessionExpired)??;
                let attached = self.shared.attached();
                self.shared.deliver(message, &attached).await
            }
            delivered => delivered,
        }
    }
}

impl Link for HttpLink {
    fn send<'a>(&'a self, message: &'a Message) -> Sending<'a> {
        Box::pin(async move { self.sent(message).await.map_err(LinkError::transport) })
    }

    fn cancel<'a>(&'a self, request: &'a RequestId, reason: &'a str) -> Sending<'a> {
        Box::pin(async move {
            let (stream, modern) = {
                let mut state = self.shared.state.lock();
                (state.streams.remove(request), state.modern)
            };
            if let Some(stream) = stream {
                stream.abort();
                return Ok(());
            }
            if modern {
                return Ok(());
            }
            let cancelled = Message::notification(
                method::CANCELLED,
                Some(json!({ "requestId": request, "reason": reason })),
            );
            self.sent(&cancelled).await.map_err(LinkError::transport)
        })
    }

    fn negotiated(&self, revision: Revision) {
        let mut state = self.shared.state.lock();
        state.modern = revision.is_modern();
        if !state.modern {
            state.attached.revision = Some(revision.as_str().to_owned());
        }
    }

    fn listen(&self) {
        self.shared.listen(&self.runtime);
    }
}

impl Drop for HttpLink {
    fn drop(&mut self) {
        self.shared.cancel.cancel();
        let shared = Arc::clone(&self.shared);
        self.runtime.spawn(async move { shared.close().await });
    }
}

impl Shared {
    pub(super) async fn arrive(&self, arrival: Arrival) -> bool {
        self.arriving.send(arrival).await.is_ok()
    }

    pub(super) fn is_listening(&self, listener: u64) -> bool {
        !self.cancel.is_cancelled() && self.state.lock().listeners == listener
    }

    pub(super) fn forget_stream(&self, request: &RequestId) {
        self.state.lock().streams.remove(request);
    }

    pub(super) async fn paused(&self, pause: Duration) -> bool {
        tokio::select! {
            () = self.cancel.cancelled() => false,
            () = tokio::time::sleep(pause) => true,
        }
    }

    pub(super) async fn stream(&self, last_event_id: Option<&str>) -> Result<Response, HttpError> {
        let attached = self.attached();
        let mut request = self
            .request(Method::GET, &attached)
            .await?
            .cancel_token(self.cancel.clone())
            .header(header::ACCEPT, EVENT_STREAM);
        if let Some(last_event_id) = last_event_id {
            request = request.header(LAST_EVENT_ID, last_event_id);
        }

        let response = self.checked(request.send().await?, &attached).await?;
        match Answer::of(&response) {
            Answer::Events => Ok(response),
            Answer::Nothing => Err(HttpError::ContentType(String::from("nothing"))),
            Answer::Json => Err(HttpError::ContentType(JSON.to_owned())),
            Answer::Other(content_type) => Err(HttpError::ContentType(content_type)),
        }
    }

    fn attached(&self) -> Attached {
        self.state.lock().attached.clone()
    }

    fn listen(self: &Arc<Self>, runtime: &Handle) {
        let listener = {
            let mut state = self.state.lock();
            state.listeners += 1;
            state.listeners
        };
        runtime.spawn(event_stream::listen(Arc::clone(self), listener));
    }

    async fn deliver_modern(
        self: &Arc<Self>,
        message: &Message,
        revision: &str,
    ) -> Result<(), HttpError> {
        let attached = Attached {
            session: None,
            revision: Some(revision.to_owned()),
        };
        let mut request = self
            .request(Method::POST, &attached)
            .await?
            .cancel_token(self.cancel.clone())
            .header(header::ACCEPT, ANSWERS);
        if let Some(method) = message.method() {
            request = request.header(MCP_METHOD, method);
        }
        if let Some(name) = named(message) {
            request = request.header(MCP_NAME, header_value(name));
        }
        for (name, value) in self.param_headers.of(message) {
            request = request.header(name, value);
        }

        let response = match self
            .checked_modern(request.json(message).send().await?)
            .await?
        {
            Checked::Passed(response) => response,
            Checked::Refused(error) => {
                if let Some(id) = message.request_id() {
                    self.arrive(Arrival::Message(Message::answer(id.clone(), Err(error))))
                        .await;
                }
                return Ok(());
            }
        };
        let Some(awaited) = message.request_id() else {
            return Ok(());
        };

        match Answer::of(&response) {
            Answer::Nothing => Ok(()),
            Answer::Json => {
                for message in messages(response).await? {
                    self.arrive(Arrival::Message(message)).await;
                }
                Ok(())
            }
            Answer::Events => {
                let mut state = self.state.lock();
                let reading = tokio::spawn(event_stream::answer(
                    Arc::clone(self),
                    response,
                    awaited.clone(),
                    Resumption::None,
                ));
                state
                    .streams
                    .insert(awaited.clone(), reading.abort_handle());
                Ok(())
            }
            Answer::Other(content_type) => Err(HttpError::ContentType(content_type)),
        }
    }

    async fn deliver(
        self: &Arc<Self>,
        message: &Message,
        attached: &Attached,
    ) -> Result<(), HttpError> {
        let response = self.post(message, attached).await?;
        if message.is_request(method::INITIALIZE) {
            self.state.lock().attached.session = text(&response, SESSION_ID);
        }
        let Some(awaited) = message.request_id() else {
            return Ok(());
        };

        match Answer::of(&response) {
            Answer::Nothing => Ok(()),
            Answer::Json => {
                for message in messages(response).await? {
                    self.arrive(Arrival::Message(message)).await;
                }
                Ok(())
            }
            Answer::Events => {
                tokio::spawn(event_stream::answer(
                    Arc::clone(self),
                    response,
                    awaited.clone(),
                    Resumption::LastEventId,
                ));
                Ok(())
            }
            Answer::Other(content_type) => Err(HttpError::ContentType(content_type)),
        }
    }

    async fn renew(self: Arc<Self>, expired: Attached) -> Result<(), HttpError> {
        let _turn = self.renewing.lock().await;
        if self.attached() != expired {
            return Ok(());
        }
        let greeting = self
            .state
            .lock()
            .greeting
            .clone()
            .ok_or(HttpError::SessionExpired)?;

        tracing::info!("starting a new session with {}", self.url);
        let greeted = self.post(&greeting, &Attached::default()).await?;
        let renewed = Attached {
            session: text(&greeted, SESSION_ID),
            revision: expired.revision,
        };
        event_stream::first_message(greeted).await?;

        let initialized = Message::notification(method::INITIALIZED, None);
        self.post(&initialized, &renewed).await?;
        self.state.lock().attached = renewed;
        self.listen(&Handle::current());
        Ok(())
    }

    async fn post(&self, message: &Message, attached: &Attached) -> Result<Response, HttpError> {
        let request = self
            .request(Method::POST, attached)
            .await?
            .cancel_token(self.cancel.clone())
            .header(header::ACCEPT, ANSWERS)
            .json(message);
        self.checked(request.send().await?, attached).await
    }

    async fn request(
        &self,
        method: Method,
        attached: &Attached,
    ) -> Result<RequestBuilder, HttpError> {
        let mut request = self
            .http
            .request(method, self.url.clone())
            .headers(self.headers.clone());
        if let Some(session) = &attached.session {
            request = request.header(SESSION_ID, session.as_str());
        }
        if let Some(revision) = &attached.revision {
            request = request.header(PROTOCOL_VERSION, revision.as_str());
        }
        if let Some(signing) = &self.signing {
            request = request.headers(signing.bearer().await?);
        }
        Ok(request)
    }

    fn challenged(response: &Response) -> Option<HttpError> {
        let challenge = text(response, header::WWW_AUTHENTICATE.as_str());
        match response.status() {
            StatusCode::UNAUTHORIZED => Some(HttpError::Unauthorized { challenge }),
            StatusCode::FORBIDDEN
                if challenge.as_deref().is_some_and(|challenge| {
                    Challenge::parse(challenge).is_insufficient_scope()
                }) =>
            {
                Some(HttpError::Unauthorized { challenge })
            }
            _ => None,
        }
    }

    async fn checked_modern(&self, response: Response) -> Result<Checked, HttpError> {
        if let Some(challenge) = Shared::challenged(&response) {
            return Err(challenge);
        }
        let status = response.status();
        if status.is_success() {
            return Ok(Checked::Passed(response));
        }
        match refusal(response).await {
            Some(error) => Ok(Checked::Refused(error)),
            None => Err(HttpError::Refused(status)),
        }
    }

    async fn checked(
        &self,
        response: Response,
        attached: &Attached,
    ) -> Result<Response, HttpError> {
        if let Some(challenge) = Shared::challenged(&response) {
            return Err(challenge);
        }
        match response.status() {
            StatusCode::NOT_FOUND if attached.session.is_some() => Err(HttpError::SessionExpired),
            _ => Ok(response.error_for_status().await?),
        }
    }

    async fn close(&self) {
        let attached = self.attached();
        if attached.session.is_none() {
            return;
        }
        let closed = match self.request(Method::DELETE, &attached).await {
            Ok(request) => request
                .timeout(CLOSING)
                .send()
                .await
                .map(drop)
                .map_err(HttpError::from),
            Err(error) => Err(error),
        };
        if let Err(error) = closed {
            tracing::debug!("failed to end the session with {}: {error}", self.url);
        }
    }
}

enum Answer {
    Nothing,
    Json,
    Events,
    Other(String),
}

impl Answer {
    fn of(response: &Response) -> Answer {
        if matches!(
            response.status(),
            StatusCode::ACCEPTED | StatusCode::NO_CONTENT
        ) {
            return Answer::Nothing;
        }
        let content_type = response.content_type().unwrap_or_default();
        let kind = content_type
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        match kind.as_str() {
            JSON => Answer::Json,
            EVENT_STREAM => Answer::Events,
            "" if response.content_length() == Some(0) => Answer::Nothing,
            _ => Answer::Other(content_type.to_owned()),
        }
    }
}

pub(super) fn is_event_stream(response: &Response) -> bool {
    matches!(Answer::of(response), Answer::Events)
}

fn modern_revision(message: &Message) -> Option<&str> {
    meta::protocol_version(message.params())
        .filter(|revision| Revision::parse(revision).is_some_and(Revision::is_modern))
}

fn named(message: &Message) -> Option<&str> {
    let key = match message.method()? {
        method::TOOLS_CALL | method::PROMPTS_GET => "name",
        method::RESOURCES_READ => "uri",
        _ => return None,
    };
    message.params()?.get(key)?.as_str()
}

async fn refusal(response: Response) -> Option<ErrorObject> {
    let body = response.bytes().await.ok()?;
    match serde_json::from_slice::<Message>(&body).ok()? {
        Message::Response {
            outcome: Err(error),
            ..
        } => Some(error),
        _ => None,
    }
}

async fn messages(response: Response) -> Result<Vec<Message>, HttpError> {
    let body: Value = response.json().await?;
    match body {
        Value::Array(batch) => batch
            .into_iter()
            .map(serde_json::from_value)
            .collect::<Result<_, _>>(),
        single => serde_json::from_value(single).map(|message| vec![message]),
    }
    .map_err(HttpError::Malformed)
}

fn text(response: &Response, name: &str) -> Option<String> {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned)
}

impl std::fmt::Debug for HttpLink {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("HttpLink")
            .field("url", &self.shared.url.as_str())
            .finish_non_exhaustive()
    }
}
