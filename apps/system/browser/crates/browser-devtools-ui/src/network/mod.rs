mod view;

use std::collections::HashMap;
use std::fmt::Write;
use std::rc::Rc;
use std::sync::Arc;

use browser_devtools::{
    EventTimings, Headers, NetworkContent, NetworkParent, Request, RequestCookie, Resend,
    ResourceChange, ResourceKind, ResponseContent, StackFrame, Throttle,
};
use rikka_app::prelude::*;
use serde_json::Value;

use crate::live::Live;
use crate::toolbox::Toolbox;

const MAX_REQUESTS: usize = 10_000;

pub(crate) use view::view;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Kind {
    #[default]
    All,
    Html,
    Css,
    Js,
    Xhr,
    Fonts,
    Images,
    Media,
    Ws,
    Other,
}

impl Kind {
    pub(crate) const ALL: [Kind; 10] = [
        Kind::All,
        Kind::Html,
        Kind::Css,
        Kind::Js,
        Kind::Xhr,
        Kind::Fonts,
        Kind::Images,
        Kind::Media,
        Kind::Ws,
        Kind::Other,
    ];

    pub(crate) fn label(self) -> Label {
        match self {
            Kind::All => tr!("devtools.network.all"),
            Kind::Html => Label::from("HTML"),
            Kind::Css => Label::from("CSS"),
            Kind::Js => Label::from("JS"),
            Kind::Xhr => Label::from("XHR"),
            Kind::Fonts => tr!("devtools.network.fonts"),
            Kind::Images => tr!("devtools.network.images"),
            Kind::Media => tr!("devtools.network.media"),
            Kind::Ws => Label::from("WS"),
            Kind::Other => tr!("devtools.network.other"),
        }
    }

    pub(crate) fn of(request: &Request) -> Kind {
        let mime = request.mime_type.to_lowercase();
        if request.cause == "websocket" {
            Kind::Ws
        } else if request.is_xhr {
            Kind::Xhr
        } else if mime.contains("html")
            || request.cause == "document"
            || request.cause == "subdocument"
        {
            Kind::Html
        } else if mime.contains("css") || request.cause == "stylesheet" {
            Kind::Css
        } else if mime.contains("javascript")
            || mime.contains("ecmascript")
            || request.cause == "script"
        {
            Kind::Js
        } else if mime.starts_with("font/") || mime.contains("font") || request.cause == "font" {
            Kind::Fonts
        } else if mime.starts_with("image/")
            || request.cause == "img"
            || request.cause == "imageset"
        {
            Kind::Images
        } else if mime.starts_with("audio/")
            || mime.starts_with("video/")
            || request.cause == "media"
        {
            Kind::Media
        } else {
            Kind::Other
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Throttling {
    #[default]
    None,
    Gprs,
    Regular2g,
    Good2g,
    Regular3g,
    Good3g,
    Lte,
    Dsl,
    Wifi,
}

impl Throttling {
    pub(crate) const ALL: [Throttling; 9] = [
        Throttling::None,
        Throttling::Gprs,
        Throttling::Regular2g,
        Throttling::Good2g,
        Throttling::Regular3g,
        Throttling::Good3g,
        Throttling::Lte,
        Throttling::Dsl,
        Throttling::Wifi,
    ];

    pub(crate) fn label(self) -> Label {
        match self {
            Throttling::None => tr!("devtools.network.no-throttling"),
            Throttling::Gprs => Label::from("GPRS"),
            Throttling::Regular2g => Label::from("Regular 2G"),
            Throttling::Good2g => Label::from("Good 2G"),
            Throttling::Regular3g => Label::from("Regular 3G"),
            Throttling::Good3g => Label::from("Good 3G"),
            Throttling::Lte => Label::from("Regular 4G / LTE"),
            Throttling::Dsl => Label::from("DSL"),
            Throttling::Wifi => Label::from("Wi-Fi"),
        }
    }

    fn profile(self) -> Option<Throttle> {
        const KILO: f64 = 1024.0;
        const MEGA: f64 = 1024.0 * 1024.0;
        const BYTES: f64 = 1.0 / 8.0;
        let (download, upload, latency) = match self {
            Throttling::None => return None,
            Throttling::Gprs => (50.0 * KILO, 20.0 * KILO, 500.0),
            Throttling::Regular2g => (250.0 * KILO, 50.0 * KILO, 300.0),
            Throttling::Good2g => (450.0 * KILO, 150.0 * KILO, 150.0),
            Throttling::Regular3g => (750.0 * KILO, 250.0 * KILO, 100.0),
            Throttling::Good3g => (1.5 * MEGA, 750.0 * KILO, 40.0),
            Throttling::Lte => (4.0 * MEGA, 3.0 * MEGA, 20.0),
            Throttling::Dsl => (2.0 * MEGA, 1.0 * MEGA, 5.0),
            Throttling::Wifi => (30.0 * MEGA, 15.0 * MEGA, 2.0),
        };
        Some(Throttle {
            download: download * BYTES,
            upload: upload * BYTES,
            latency,
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum Detail {
    #[default]
    Headers,
    Cookies,
    Request,
    Response,
    Timings,
    Security,
    Stack,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Column {
    Status,
    Method,
    Domain,
    File,
    Initiator,
    Type,
    Transferred,
    Size,
    Timeline,
}

impl Column {
    pub(crate) const ALL: [Column; 9] = [
        Column::Status,
        Column::Method,
        Column::Domain,
        Column::File,
        Column::Initiator,
        Column::Type,
        Column::Transferred,
        Column::Size,
        Column::Timeline,
    ];
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Details {
    pub(crate) request: String,
    pub(crate) request_headers: Option<Headers>,
    pub(crate) response_headers: Option<Headers>,
    pub(crate) request_cookies: Option<Vec<RequestCookie>>,
    pub(crate) response_cookies: Option<Vec<RequestCookie>>,
    pub(crate) post: Option<String>,
    pub(crate) response: Option<(ResponseContent, String)>,
    pub(crate) timings: Option<EventTimings>,
    pub(crate) security: Option<Value>,
    pub(crate) stack: Option<Vec<StackFrame>>,
    pub(crate) response_text: Option<TextDocumentHandle>,
}

#[derive(Clone, Debug)]
pub(crate) struct TextDocumentHandle(pub(crate) TextDocument);

impl PartialEq for TextDocumentHandle {
    fn eq(&self, other: &TextDocumentHandle) -> bool {
        self.0.same(&other.0)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Markers {
    pub(crate) content_loaded: Option<f64>,
    pub(crate) loaded: Option<f64>,
}

#[derive(State)]
pub(crate) struct NetworkPanel {
    #[untracked]
    network: Option<NetworkParent>,
    #[untracked]
    content: Option<NetworkContent>,
    #[untracked]
    index: HashMap<String, usize>,
    #[untracked]
    filter: TextDocument,
    #[untracked]
    block_input: TextDocument,
    requests: Tracked<Arc<Vec<Arc<Request>>>>,
    selected: Tracked<Option<String>>,
    kind: Tracked<Kind>,
    throttling: Tracked<Throttling>,
    sort: Tracked<Option<(Column, bool)>>,
    detail: Tracked<Detail>,
    details: Tracked<Option<Rc<Details>>>,
    markers: Tracked<Markers>,
    blocked: Tracked<Arc<Vec<String>>>,
    blocking: Tracked<bool>,
    detail_ratio: Tracked<f32>,
    raw_headers: Tracked<bool>,
    filter_revision: Tracked<u64>,
}

impl NetworkPanel {
    pub(crate) fn new() -> NetworkPanel {
        NetworkPanel {
            network: None,
            content: None,
            index: HashMap::new(),
            filter: TextDocument::new(""),
            block_input: TextDocument::new(""),
            requests: Tracked::new(Arc::new(Vec::new())),
            selected: Tracked::new(None),
            kind: Tracked::new(Kind::All),
            throttling: Tracked::new(Throttling::None),
            sort: Tracked::new(None),
            detail: Tracked::new(Detail::Headers),
            details: Tracked::new(None),
            markers: Tracked::new(Markers::default()),
            blocked: Tracked::new(Arc::new(Vec::new())),
            blocking: Tracked::new(false),
            detail_ratio: Tracked::new(0.55),
            raw_headers: Tracked::new(false),
            filter_revision: Tracked::new(0),
        }
    }

    pub(crate) fn attach(&mut self, live: &Live, persist: bool) {
        self.network = live.base.network.clone();
        self.content = live.network_content();
        self.send_persist(live, persist);
    }

    pub(crate) fn resources(&mut self, change: &ResourceChange, persist: bool) {
        match change {
            ResourceChange::Available(ResourceKind::NetworkEvent, requests) => {
                let list = Arc::make_mut(&mut self.requests);
                for request in requests.iter().filter_map(Request::from_resource) {
                    self.index.insert(request.id.clone(), list.len());
                    list.push(Arc::new(request));
                }
                if list.len() > MAX_REQUESTS {
                    list.drain(..list.len() - MAX_REQUESTS);
                    self.index = list
                        .iter()
                        .enumerate()
                        .map(|(at, request)| (request.id.clone(), at))
                        .collect();
                }
            }
            ResourceChange::Updated(ResourceKind::NetworkEvent, updates) => {
                let list = Arc::make_mut(&mut self.requests);
                for update in updates {
                    if let Some(at) = self.index.get(&update.resource_id).copied()
                        && let Some(request) = list.get_mut(at)
                    {
                        Arc::make_mut(request).apply(&update.updates);
                    }
                }
            }
            ResourceChange::Available(ResourceKind::DocumentEvent, events) => {
                for event in events {
                    let time = event.get("time").and_then(Value::as_f64);
                    match event.get("name").and_then(Value::as_str) {
                        Some("will-navigate")
                            if event.get("isFrameSwitching").and_then(Value::as_bool)
                                != Some(true) =>
                        {
                            if !persist {
                                self.clear();
                            }
                        }
                        Some("dom-interactive") => {
                            let mut markers = *self.markers;
                            markers.content_loaded = time;
                            self.markers.set(markers);
                        }
                        Some("dom-complete") => {
                            let mut markers = *self.markers;
                            markers.loaded = time;
                            self.markers.set(markers);
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    pub(crate) fn clear(&mut self) {
        self.requests.set(Arc::new(Vec::new()));
        self.index.clear();
        self.selected.set(None);
        self.details.set(None);
        self.markers.set(Markers::default());
    }

    pub(crate) fn request(&self, id: &str) -> Option<Arc<Request>> {
        self.index
            .get(id)
            .and_then(|at| self.requests.get(*at))
            .cloned()
    }

    pub(crate) fn select(&mut self, live: &Live, id: Option<String>) {
        if *self.selected == id {
            return;
        }
        self.selected.set(id.clone());
        self.details.set(id.map(|id| {
            Rc::new(Details {
                request: id,
                ..Details::default()
            })
        }));
        self.load_detail(live);
    }

    pub(crate) fn set_detail(&mut self, live: &Live, detail: Detail) {
        self.detail.set(detail);
        self.load_detail(live);
    }

    fn load_detail(&mut self, live: &Live) {
        let Some(id) = (*self.selected).clone() else {
            return;
        };
        let Some(front) = self
            .request(&id)
            .and_then(|request| request.front(live.client()))
        else {
            return;
        };
        let details = (*self.details).clone().unwrap_or_default();
        let client = live.client().clone();
        let expected = id.clone();
        let apply = move |toolbox: &mut Toolbox, change: Box<dyn FnOnce(&mut Details) + Send>| {
            let network = &mut toolbox.network;
            if network.selected.as_deref() != Some(expected.as_str()) {
                return;
            }
            let mut details = (*network.details).as_deref().cloned().unwrap_or_default();
            change(&mut details);
            if let Some((_, text)) = &details.response
                && details.response_text.is_none()
            {
                details.response_text = Some(TextDocumentHandle(TextDocument::new(text)));
            }
            network.details.set(Some(Rc::new(details)));
        };
        match *self.detail {
            Detail::Headers if details.request_headers.is_none() => {
                let request = front.request_headers();
                let response = front.response_headers();
                live.run(
                    async move { Ok((request.await?, response.await.ok())) },
                    move |toolbox: &mut Toolbox,
                          (request, response): (Headers, Option<Headers>)| {
                        apply(
                            toolbox,
                            Box::new(move |details| {
                                details.request_headers = Some(request);
                                details.response_headers = response;
                            }),
                        );
                    },
                );
            }
            Detail::Cookies if details.request_cookies.is_none() => {
                let request = front.request_cookies();
                let response = front.response_cookies();
                live.run(
                    async move { Ok((request.await.unwrap_or_default(), response.await.unwrap_or_default())) },
                    move |toolbox: &mut Toolbox, (request, response): (Vec<RequestCookie>, Vec<RequestCookie>)| {
                        apply(toolbox, Box::new(move |details| {
                            details.request_cookies = Some(request);
                            details.response_cookies = Some(response);
                        }));
                    },
                );
            }
            Detail::Request if details.post.is_none() => {
                let post = front.post_data();
                let client = client.clone();
                live.run(
                    async move { post.await?.text.fetch(&client).await },
                    move |toolbox: &mut Toolbox, text: String| {
                        apply(toolbox, Box::new(move |details| details.post = Some(text)));
                    },
                );
            }
            Detail::Response if details.response.is_none() => {
                let content = front.response_content();
                live.run(
                    async move {
                        let content = content.await?;
                        let text = content.text.fetch(&client).await?;
                        Ok((content, text))
                    },
                    move |toolbox: &mut Toolbox, (content, text): (ResponseContent, String)| {
                        let shown = pretty_body(&content.mime_type, &text);
                        apply(
                            toolbox,
                            Box::new(move |details| details.response = Some((content, shown))),
                        );
                    },
                );
            }
            Detail::Timings if details.timings.is_none() => {
                live.run(
                    front.timings(),
                    move |toolbox: &mut Toolbox, timings: EventTimings| {
                        apply(
                            toolbox,
                            Box::new(move |details| details.timings = Some(timings)),
                        );
                    },
                );
            }
            Detail::Security if details.security.is_none() => {
                live.run(
                    front.security(),
                    move |toolbox: &mut Toolbox, security: Value| {
                        apply(
                            toolbox,
                            Box::new(move |details| details.security = Some(security)),
                        );
                    },
                );
            }
            Detail::Stack if details.stack.is_none() => {
                live.run(
                    front.stacktrace(),
                    move |toolbox: &mut Toolbox, stack: Vec<StackFrame>| {
                        apply(
                            toolbox,
                            Box::new(move |details| details.stack = Some(stack)),
                        );
                    },
                );
            }
            _ => {}
        }
    }

    pub(crate) fn set_kind(&mut self, kind: Kind) {
        self.kind.set(kind);
    }

    pub(crate) fn filter_changed(&mut self) {
        let next = *self.filter_revision + 1;
        self.filter_revision.set(next);
    }

    pub(crate) fn send_persist(&self, live: &Live, persist: bool) {
        if let Some(network) = &self.network {
            live.run(network.set_persist(persist), |_, ()| {});
        }
    }

    pub(crate) fn set_throttling(&mut self, live: &Live, throttling: Throttling) {
        self.throttling.set(throttling);
        if let Some(network) = &self.network {
            live.run(network.set_throttle(throttling.profile()), |_, ()| {});
        }
    }

    pub(crate) fn sort_by(&mut self, column: Column) {
        let next = match *self.sort {
            Some((current, false)) if current == column => Some((column, true)),
            Some((current, true)) if current == column => None,
            _ => Some((column, false)),
        };
        self.sort.set(next);
    }

    pub(crate) fn block(&mut self, live: &Live, url: &str) {
        if url.trim().is_empty() || self.blocked.iter().any(|known| known == url) {
            return;
        }
        Arc::make_mut(&mut self.blocked).push(url.to_owned());
        self.push_blocked(live);
    }

    pub(crate) fn unblock(&mut self, live: &Live, url: &str) {
        Arc::make_mut(&mut self.blocked).retain(|known| known != url);
        self.push_blocked(live);
    }

    pub(crate) fn add_block_from_input(&mut self, live: &Live) {
        let url = self.block_input.text();
        self.block_input.reset("");
        self.block(live, url.trim());
    }

    fn push_blocked(&mut self, live: &Live) {
        if let Some(network) = &self.network {
            live.run(network.set_blocked_urls(&self.blocked), |_, ()| {});
        }
    }

    pub(crate) fn copy_as_curl(&mut self, live: &Live, id: &str) {
        let Some(request) = self.request(id) else {
            return;
        };
        let Some(front) = request.front(live.client()) else {
            return;
        };
        let headers = front.request_headers();
        let post = front.post_data();
        let client = live.client().clone();
        live.run(
            async move {
                let headers = headers.await?;
                let body = match post.await {
                    Ok(post) => post
                        .text
                        .fetch(&client)
                        .await
                        .ok()
                        .filter(|body| !body.is_empty()),
                    Err(_) => None,
                };
                Ok((headers, body))
            },
            move |_: &mut Toolbox, (headers, body): (Headers, Option<String>)| {
                rikka_ui::clipboard::set_text(&curl(&request, &headers, body.as_deref()));
            },
        );
    }

    pub(crate) fn copy_response(&mut self, live: &Live, id: &str) {
        let Some(front) = self
            .request(id)
            .and_then(|request| request.front(live.client()))
        else {
            return;
        };
        let content = front.response_content();
        let client = live.client().clone();
        live.run(
            async move { content.await?.text.fetch(&client).await },
            |_: &mut Toolbox, text: String| rikka_ui::clipboard::set_text(&text),
        );
    }

    pub(crate) fn resend(&mut self, live: &Live, id: &str) {
        let (Some(request), Some(content)) = (self.request(id), self.content.clone()) else {
            return;
        };
        let Some(front) = request.front(live.client()) else {
            return;
        };
        let headers = front.request_headers();
        let post = front.post_data();
        let client = live.client().clone();
        live.run(
            async move {
                let headers = headers.await?;
                let body = match post.await {
                    Ok(post) => post
                        .text
                        .fetch(&client)
                        .await
                        .ok()
                        .filter(|body| !body.is_empty()),
                    Err(_) => None,
                };
                let mut pairs = Vec::new();
                for header in headers.headers {
                    pairs.push((
                        header.name,
                        header.value.fetch(&client).await.unwrap_or_default(),
                    ));
                }
                content
                    .send(&Resend {
                        url: request.url.clone(),
                        method: request.method.clone(),
                        headers: pairs,
                        body,
                        cause: request.cause.clone(),
                    })
                    .await
            },
            |_, _| {},
        );
    }

    pub(crate) fn visible(&self) -> Vec<Arc<Request>> {
        let kind = *self.kind;
        let text = self.filter.text().to_lowercase();
        let _ = *self.filter_revision;
        let mut visible: Vec<Arc<Request>> = self
            .requests
            .iter()
            .filter(|request| kind == Kind::All || Kind::of(request) == kind)
            .filter(|request| text.is_empty() || matches_filter(request, &text))
            .cloned()
            .collect();
        if let Some((column, descending)) = *self.sort {
            match column {
                Column::Domain => {
                    visible.sort_by_cached_key(|request| crate::widgets::host_of(&request.url))
                }
                Column::File => {
                    visible.sort_by_cached_key(|request| crate::widgets::short_url(&request.url))
                }
                Column::Status => visible.sort_by(|a, b| a.status.cmp(&b.status)),
                Column::Method => visible.sort_by(|a, b| a.method.cmp(&b.method)),
                Column::Initiator => visible.sort_by(|a, b| a.cause.cmp(&b.cause)),
                Column::Type => visible.sort_by(|a, b| a.mime_type.cmp(&b.mime_type)),
                Column::Transferred => visible.sort_by_key(|request| request.transferred_size),
                Column::Size => visible.sort_by_key(|request| request.content_size),
                Column::Timeline => visible.sort_by(|a, b| a.started.total_cmp(&b.started)),
            }
            if descending {
                visible.reverse();
            }
        }
        visible
    }
}

fn matches_filter(request: &Request, text: &str) -> bool {
    for part in text.split_whitespace() {
        let (negated, part) = match part.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, part),
        };
        let matched = match part.split_once(':') {
            Some(("status-code", value)) => request.status.as_deref() == Some(value),
            Some(("method", value)) => request.method.eq_ignore_ascii_case(value),
            Some(("domain", value)) => crate::widgets::host_of(&request.url)
                .contains(browser_pages::host_key(value).as_str()),
            Some(("mime-type", value)) => request.mime_type.to_lowercase().contains(value),
            Some(("larger-than", value)) => value
                .parse::<u64>()
                .ok()
                .is_some_and(|limit| request.content_size.unwrap_or(0) > limit),
            Some(("is", "cached")) => request.from_cache,
            Some(("is", "running")) => !request.complete,
            Some(("cause", value)) => request.cause.contains(value),
            _ => request.url.to_lowercase().contains(part),
        };
        if matched == negated {
            return false;
        }
    }
    true
}

fn pretty_body(mime: &str, text: &str) -> String {
    if mime.contains("json")
        && let Ok(value) = serde_json::from_str::<Value>(text)
        && let Ok(pretty) = serde_json::to_string_pretty(&value)
    {
        return pretty;
    }
    text.to_owned()
}

fn shell_quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', "'\\''"))
}

fn curl(request: &Request, headers: &Headers, body: Option<&str>) -> String {
    let mut command = format!("curl {}", shell_quote(&request.url));
    if request.method != "GET" && !(request.method == "POST" && body.is_some()) {
        let _ = write!(command, " -X {}", request.method);
    }
    for header in &headers.headers {
        if header.name.eq_ignore_ascii_case("content-length")
            || header.name.eq_ignore_ascii_case("host")
        {
            continue;
        }
        let _ = write!(
            command,
            " -H {}",
            shell_quote(&format!("{}: {}", header.name, header.value.initial()))
        );
    }
    if let Some(body) = body {
        let _ = write!(command, " --data-raw {}", shell_quote(body));
    }
    command
}
