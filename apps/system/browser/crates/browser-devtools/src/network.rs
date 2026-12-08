use std::future::Future;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::actor::ActorId;
use crate::client::Client;
use crate::console::StackFrame;
use crate::error::Result;
use crate::front::{Front, LongString};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Request {
    pub id: String,
    pub actor: Option<ActorId>,
    pub method: String,
    pub url: String,
    pub is_xhr: bool,
    pub cause: String,
    pub cause_uri: Option<String>,
    pub stacktrace_available: bool,
    pub started: f64,
    pub started_text: String,
    pub is_navigation: bool,
    pub is_tracker: bool,
    pub blocked_reason: Option<String>,
    pub extension: Option<String>,
    pub status: Option<String>,
    pub status_text: String,
    pub http_version: String,
    pub remote_address: String,
    pub remote_port: Option<u64>,
    pub mime_type: String,
    pub content_size: Option<u64>,
    pub transferred_size: Option<u64>,
    pub total_time: Option<f64>,
    pub waiting_time: Option<f64>,
    pub security_state: Option<String>,
    pub from_cache: bool,
    pub from_service_worker: bool,
    pub is_redirect: bool,
    pub priority: Option<i64>,
    pub inner_window_id: Option<u64>,
    pub complete: bool,
}

fn text(value: &Value, name: &str) -> Option<String> {
    value.get(name).and_then(Value::as_str).map(str::to_owned)
}

impl Request {
    #[must_use]
    pub fn from_resource(value: &Value) -> Option<Request> {
        let id = crate::resources::resource_id(value)?;
        let cause = value.get("cause");
        let blocked = text(value, "blockedReason").or_else(|| {
            value
                .get("blockedReason")
                .and_then(Value::as_u64)
                .filter(|reason| *reason != 0)
                .map(|reason| reason.to_string())
        });
        let mut request = Request {
            id,
            actor: text(value, "actor").map(|actor| ActorId::from(actor.as_str())),
            method: text(value, "method").unwrap_or_else(|| "GET".to_owned()),
            url: text(value, "url").unwrap_or_default(),
            is_xhr: value
                .get("isXHR")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            cause: cause
                .and_then(|cause| cause.get("type"))
                .and_then(Value::as_str)
                .unwrap_or("other")
                .to_owned(),
            cause_uri: cause.and_then(|cause| text(cause, "loadingDocumentUri")),
            stacktrace_available: cause
                .and_then(|cause| cause.get("stacktraceAvailable"))
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            started: value
                .get("timeStamp")
                .and_then(Value::as_f64)
                .unwrap_or_default(),
            started_text: text(value, "startedDateTime").unwrap_or_default(),
            is_navigation: value
                .get("isNavigationRequest")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            is_tracker: value
                .get("isThirdPartyTrackingResource")
                .and_then(Value::as_bool)
                .unwrap_or_default(),
            blocked_reason: blocked.filter(|reason| {
                reason != "unknown" || value.get("blockedReason").is_some_and(Value::is_string)
            }),
            extension: text(value, "extension"),
            inner_window_id: value.get("innerWindowId").and_then(Value::as_u64),
            priority: value.get("priority").and_then(Value::as_i64),
            ..Request::default()
        };
        request.apply(value);
        Some(request)
    }

    pub fn apply(&mut self, updates: &Value) {
        let number = |name: &str| updates.get(name).and_then(Value::as_f64);
        let unsigned = |name: &str| updates.get(name).and_then(Value::as_u64);
        let flag = |name: &str| updates.get(name).and_then(Value::as_bool);
        if let Some(status) = updates.get("status") {
            self.status = match status {
                Value::String(status) => Some(status.clone()),
                Value::Number(status) => Some(status.to_string()),
                _ => self.status.take(),
            };
        }
        if let Some(status_text) = text(updates, "statusText") {
            self.status_text = status_text;
        }
        if let Some(version) = text(updates, "httpVersion") {
            self.http_version = version;
        }
        if let Some(address) = text(updates, "remoteAddress") {
            self.remote_address = address;
        }
        if let Some(port) = unsigned("remotePort") {
            self.remote_port = Some(port);
        }
        if let Some(mime_type) = text(updates, "mimeType") {
            self.mime_type = mime_type;
        }
        if let Some(size) = unsigned("contentSize") {
            self.content_size = Some(size);
        }
        if let Some(size) = unsigned("transferredSize") {
            self.transferred_size = Some(size);
        }
        if let Some(time) = number("totalTime") {
            self.total_time = Some(time);
            self.complete = true;
        }
        if let Some(time) = number("waitingTime") {
            self.waiting_time = Some(time);
        }
        if let Some(state) = text(updates, "securityState") {
            self.security_state = Some(state);
        }
        if let Some(cached) = flag("fromCache") {
            self.from_cache = cached;
        }
        if let Some(worker) = flag("fromServiceWorker") {
            self.from_service_worker = worker;
        }
        if let Some(redirect) = flag("isRedirect") {
            self.is_redirect = redirect;
        }
        if let Some(priority) = updates.get("priority").and_then(Value::as_i64) {
            self.priority = Some(priority);
        }
        if let Some(reason) = text(updates, "blockedReason").filter(|reason| !reason.is_empty()) {
            self.blocked_reason = Some(reason);
        }
        if flag("responseContentAvailable") == Some(true) && self.total_time.is_some() {
            self.complete = true;
        }
    }

    #[must_use]
    pub fn front(&self, client: &Client) -> Option<NetworkEvent> {
        self.actor
            .as_ref()
            .map(|actor| NetworkEvent(Front::new(client, actor.clone())))
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Header {
    pub name: String,
    #[serde(default)]
    pub value: LongString,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Headers {
    #[serde(default)]
    pub headers: Vec<Header>,
    #[serde(default)]
    pub headers_size: u64,
    #[serde(default)]
    pub raw_headers: Option<LongString>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestCookie {
    pub name: String,
    #[serde(default)]
    pub value: LongString,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub expires: Option<String>,
    #[serde(default)]
    pub http_only: Option<bool>,
    #[serde(default)]
    pub secure: Option<bool>,
    #[serde(default)]
    pub same_site: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PostData {
    pub text: LongString,
    pub discarded: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ResponseContent {
    pub mime_type: String,
    pub text: LongString,
    pub encoding: Option<String>,
    pub size: Option<u64>,
    pub discarded: bool,
}

#[derive(Clone, Debug, PartialEq, Default, Deserialize)]
pub struct Timings {
    #[serde(default)]
    pub blocked: f64,
    #[serde(default)]
    pub dns: f64,
    #[serde(default)]
    pub connect: f64,
    #[serde(default)]
    pub ssl: f64,
    #[serde(default)]
    pub send: f64,
    #[serde(default)]
    pub wait: f64,
    #[serde(default)]
    pub receive: f64,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct EventTimings {
    pub timings: Timings,
    pub total: f64,
    pub server: Vec<(String, f64, String)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkEvent(Front);

impl NetworkEvent {
    #[must_use]
    pub fn actor(&self) -> &ActorId {
        self.0.actor()
    }

    pub fn request_headers(
        &self,
    ) -> impl Future<Output = Result<Headers>> + Send + 'static + use<> {
        self.0.call("getRequestHeaders", json!({}))
    }

    pub fn response_headers(
        &self,
    ) -> impl Future<Output = Result<Headers>> + Send + 'static + use<> {
        self.0.call("getResponseHeaders", json!({}))
    }

    pub fn request_cookies(
        &self,
    ) -> impl Future<Output = Result<Vec<RequestCookie>>> + Send + 'static + use<> {
        self.0.field("getRequestCookies", json!({}), "cookies")
    }

    pub fn response_cookies(
        &self,
    ) -> impl Future<Output = Result<Vec<RequestCookie>>> + Send + 'static + use<> {
        self.0.field("getResponseCookies", json!({}), "cookies")
    }

    pub fn post_data(&self) -> impl Future<Output = Result<PostData>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("getRequestPostData", json!({}));
        async move {
            let reply = reply.await?;
            Ok(PostData {
                text: reply
                    .get("postData")
                    .and_then(|data| data.get("text"))
                    .and_then(LongString::from_value)
                    .unwrap_or_default(),
                discarded: reply
                    .get("postDataDiscarded")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
            })
        }
    }

    pub fn response_content(
        &self,
    ) -> impl Future<Output = Result<ResponseContent>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("getResponseContent", json!({}));
        async move {
            let reply = reply.await?;
            let content = reply.get("content").cloned().unwrap_or(Value::Null);
            Ok(ResponseContent {
                mime_type: text(&content, "mimeType").unwrap_or_default(),
                text: content
                    .get("text")
                    .and_then(LongString::from_value)
                    .unwrap_or_default(),
                encoding: text(&content, "encoding"),
                size: content.get("size").and_then(Value::as_u64),
                discarded: reply
                    .get("contentDiscarded")
                    .and_then(Value::as_bool)
                    .unwrap_or_default(),
            })
        }
    }

    pub fn timings(&self) -> impl Future<Output = Result<EventTimings>> + Send + 'static + use<> {
        let reply = self.0.call::<Value>("getEventTimings", json!({}));
        async move {
            let reply = reply.await?;
            Ok(EventTimings {
                timings: reply
                    .get("timings")
                    .and_then(|timings| serde_json::from_value(timings.clone()).ok())
                    .unwrap_or_default(),
                total: reply
                    .get("totalTime")
                    .and_then(Value::as_f64)
                    .unwrap_or_default(),
                server: reply
                    .get("serverTimings")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|timing| {
                        (
                            text(timing, "name").unwrap_or_default(),
                            timing
                                .get("duration")
                                .and_then(Value::as_f64)
                                .unwrap_or_default(),
                            text(timing, "description").unwrap_or_default(),
                        )
                    })
                    .collect(),
            })
        }
    }

    pub fn security(&self) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        self.0.field("getSecurityInfo", json!({}), "securityInfo")
    }

    pub fn stacktrace(
        &self,
    ) -> impl Future<Output = Result<Vec<StackFrame>>> + Send + 'static + use<> {
        let reply = self
            .0
            .field::<Value>("getStackTrace", json!({}), "stacktrace");
        async move { Ok(serde_json::from_value(reply.await?).unwrap_or_default()) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throttle {
    pub download: f64,
    pub upload: f64,
    pub latency: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkParent(Front);

impl NetworkParent {
    #[must_use]
    pub fn new(front: Front) -> NetworkParent {
        NetworkParent(front)
    }

    pub fn set_persist(
        &self,
        persist: bool,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("setPersist", json!({ "options": persist }))
    }

    pub fn set_throttle(
        &self,
        throttle: Option<Throttle>,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        match throttle {
            Some(throttle) => self.0.done(
                "setNetworkThrottling",
                json!({
                    "options": {
                        "downloadThroughput": throttle.download,
                        "uploadThroughput": throttle.upload,
                        "latency": throttle.latency,
                    }
                }),
            ),
            None => self.0.done("clearNetworkThrottling", json!({})),
        }
    }

    pub fn set_blocked_urls(
        &self,
        urls: &[String],
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0.done("setBlockedUrls", json!({ "urls": urls }))
    }

    pub fn block_request(
        &self,
        url: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("blockRequest", json!({ "filters": { "url": url } }))
    }

    pub fn unblock_request(
        &self,
        url: &str,
    ) -> impl Future<Output = Result<()>> + Send + 'static + use<> {
        self.0
            .done("unblockRequest", json!({ "filters": { "url": url } }))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Resend {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    pub cause: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NetworkContent(Front);

impl NetworkContent {
    #[must_use]
    pub fn new(client: &Client, actor: ActorId) -> NetworkContent {
        NetworkContent(Front::new(client, actor))
    }

    pub fn send(
        &self,
        request: &Resend,
    ) -> impl Future<Output = Result<Value>> + Send + 'static + use<> {
        let headers: Vec<Value> = request
            .headers
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        self.0.call(
            "sendHTTPRequest",
            json!({
                "request": {
                    "url": request.url,
                    "method": request.method,
                    "headers": headers,
                    "body": request.body,
                    "cause": { "type": request.cause },
                }
            }),
        )
    }
}
