use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use bilibili_api::sign::{app_sign, device_uuid, query_string, risk_params};
use bilibili_api::{
    APP_USER_AGENT, Body, Credentials, Csrf, Error, Method, Request, Result, Signing, USER_AGENT,
    activation_payload, envelope, parse_body,
};
use rikka_net::{Bytes, HeaderMap, header};
use rikka_sync::Mutex;
use serde_json::Value;

use crate::device::{DEVICE_COOKIES, Device};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
const TICKET_MARGIN: u64 = 60 * 60;
const MOST_BINARY: usize = 64 * 1024 * 1024;
const APP_HOST: &str = "https://app.bilibili.com";
const PRECONDITION_FAILED: u16 = 412;

pub(crate) type Keeper = Arc<dyn Fn(&Credentials) + Send + Sync>;

pub(crate) struct Session {
    http: rikka_net::Client,
    device: Arc<Device>,
    account: Option<Mutex<Credentials>>,
    keeper: Option<Keeper>,
    device_id: String,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Session")
            .field("signed_in", &self.account.is_some())
            .finish_non_exhaustive()
    }
}

impl Session {
    pub(crate) fn new(
        device: Arc<Device>,
        account: Option<(Credentials, Keeper)>,
    ) -> Result<Session> {
        let http = rikka_net::Client::builder()
            .timeout(REQUEST_TIMEOUT)
            .cookies(false)
            .build()
            .map_err(Error::unreachable)?;
        let (account, keeper) = match account {
            Some((credentials, keeper)) => (Some(Mutex::new(credentials)), Some(keeper)),
            None => (None, None),
        };
        Ok(Session {
            http,
            device,
            account,
            keeper,
            device_id: bilibili_api::sign::uuid_v4().to_uppercase(),
        })
    }

    pub(crate) fn device_id(&self) -> String {
        self.device_id.clone()
    }

    pub(crate) fn credentials(&self) -> Option<Credentials> {
        self.account.as_ref().map(|account| account.lock().clone())
    }

    pub(crate) fn csrf(&self) -> Option<String> {
        self.account
            .as_ref()
            .and_then(|account| account.lock().csrf().map(str::to_owned))
    }

    pub(crate) fn buvid(&self) -> String {
        self.device.cookie("buvid3").unwrap_or_default()
    }

    fn cookie_header(&self) -> String {
        let mut cookies = self.device.cookies();
        if let Some(account) = &self.account {
            cookies.extend(account.lock().cookies.clone());
        }
        cookies
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ")
    }

    fn absorb(&self, headers: &HeaderMap) {
        let mut device = Vec::new();
        let mut changed = false;
        for value in headers.get_all(header::SET_COOKIE) {
            let Ok(text) = value.to_str() else {
                continue;
            };
            let Some((name, value)) = text.split(';').next().and_then(|pair| pair.split_once('='))
            else {
                continue;
            };
            let (name, value) = (name.trim().to_owned(), value.trim().to_owned());
            if name.is_empty() || value.is_empty() {
                continue;
            }
            if DEVICE_COOKIES.contains(&name.as_str()) {
                device.push((name, value));
            } else if let Some(account) = &self.account {
                let mut credentials = account.lock();
                if credentials.cookies.get(&name) != Some(&value) {
                    credentials.cookies.insert(name, value);
                    changed = true;
                }
            }
        }
        if !device.is_empty() {
            self.device.set_cookies(device);
        }
        if changed {
            self.keep();
        }
    }

    fn keep(&self) {
        if let (Some(keeper), Some(credentials)) = (&self.keeper, self.credentials()) {
            keeper(&credentials);
        }
    }

    pub(crate) fn replace(&self, credentials: Credentials) {
        if let Some(account) = &self.account {
            *account.lock() = credentials;
            self.keep();
        }
    }

    async fn prepare(&self, request: &Request) -> Result<rikka_net::RequestBuilder> {
        let now = rikka_types::unix_seconds();
        let mut query = request.query.clone();
        let mut form = match &request.body {
            Body::Form(form) => Some(form.clone()),
            Body::None | Body::Json(_) => None,
        };
        let csrf = || self.csrf().ok_or(Error::SignedOut);
        match request.csrf {
            Csrf::None => {}
            Csrf::Query => query.push(("csrf".to_owned(), csrf()?)),
            Csrf::Form => form
                .get_or_insert_default()
                .push(("csrf".to_owned(), csrf()?)),
            Csrf::FormAndToken => {
                let token = csrf()?;
                let form = form.get_or_insert_default();
                form.push(("csrf".to_owned(), token.clone()));
                form.push(("csrf_token".to_owned(), token));
            }
        }
        let app_host = request.url.starts_with(APP_HOST);
        match request.signing {
            Signing::Plain => {}
            Signing::Wbi => {
                if request.risk {
                    query.extend(risk_params());
                }
                let keys = self.wbi_keys().await?;
                query = keys.sign(&query, now);
            }
            Signing::App => {
                let access = self
                    .credentials()
                    .and_then(|credentials| credentials.tokens)
                    .map(|tokens| tokens.access)
                    .filter(|_| app_host);
                match (&mut form, request.method) {
                    (Some(form), Method::Post) => *form = app_sign(form, now),
                    _ => {
                        if let Some(access) = access {
                            query.push(("access_key".to_owned(), access));
                        }
                        query = app_sign(&query, now);
                    }
                }
            }
        }
        let url = match query.is_empty() {
            true => request.url.clone(),
            false => format!("{}?{}", request.url, query_string(&query)),
        };
        let mut builder = match request.method {
            Method::Get => self.http.get(url.as_str()),
            Method::Post => self.http.post(url.as_str()),
        };
        if app_host {
            builder = builder
                .header(header::USER_AGENT, APP_USER_AGENT)
                .header("app-key", "android64")
                .header("env", "prod")
                .header("x-bili-aurora-zone", "sh001")
                .header("bili-http-engine", "cronet");
            if let Some(mid) = self.credentials().and_then(|credentials| credentials.mid()) {
                builder = builder.header("x-bili-mid", mid.to_string());
            }
        } else {
            builder = builder
                .header(header::USER_AGENT, USER_AGENT)
                .header(header::REFERER, request.referer.as_str())
                .header(header::COOKIE, self.cookie_header());
            if let Some(origin) = &request.origin {
                builder = builder.header(header::ORIGIN, origin.as_str());
            }
        }
        builder = match (&request.body, form) {
            (Body::Json(value), _) => builder.json(value),
            (_, Some(form)) => builder
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                .body(query_string(&form)),
            (_, None) => builder,
        };
        Ok(builder)
    }

    async fn checked(&self, request: &Request) -> Result<rikka_net::Response> {
        let response = self
            .prepare(request)
            .await?
            .send()
            .await
            .map_err(Error::unreachable)?;
        self.absorb(response.headers());
        let status = response.status().as_u16();
        if status == PRECONDITION_FAILED {
            return Err(Error::Risk(-i64::from(PRECONDITION_FAILED)));
        }
        if !(200..300).contains(&status) {
            let body = response.text().await.unwrap_or_default();
            if let Ok(value) = parse_body(&body) {
                envelope(&value)?;
            }
            return Err(Error::Refused {
                code: i64::from(status),
                message: format!("HTTP {status}"),
            });
        }
        Ok(response)
    }

    async fn text_once(&self, request: &Request) -> Result<String> {
        self.checked(request)
            .await?
            .text()
            .await
            .map_err(Error::unreachable)
    }

    pub(crate) async fn text(&self, request: &Request) -> Result<String> {
        self.ensure_device().await;
        self.text_once(request).await
    }

    pub(crate) async fn body(&self, request: &Request) -> Result<Value> {
        self.ensure_device().await;
        let value = parse_body(&self.text_once(request).await?)?;
        match envelope(&value) {
            Err(Error::Risk(_)) if request.signing == Signing::Wbi => {
                self.device.forget_wbi();
                parse_body(&self.text_once(request).await?)
            }
            _ => Ok(value),
        }
    }

    pub(crate) async fn data(&self, request: &Request) -> Result<Value> {
        let value = self.body(request).await?;
        envelope(&value).cloned()
    }

    pub(crate) async fn bytes(&self, request: &Request) -> Result<Bytes> {
        self.ensure_device().await;
        self.checked(request)
            .await?
            .bytes_limited(MOST_BINARY)
            .await
            .map_err(Error::unreachable)
    }

    pub(crate) async fn landing(&self, request: &Request) -> Result<String> {
        let response = self
            .prepare(request)
            .await?
            .send()
            .await
            .map_err(Error::unreachable)?;
        Ok(response.url().to_string())
    }

    async fn wbi_keys(&self) -> Result<bilibili_api::sign::WbiKeys> {
        let now = rikka_types::unix_seconds();
        if let Some(keys) = self.device.wbi(now) {
            return Ok(keys);
        }
        let nav = Request::nav();
        let response = self
            .http
            .get(nav.url.as_str())
            .header(header::USER_AGENT, USER_AGENT)
            .header(header::REFERER, nav.referer.as_str())
            .header(header::COOKIE, self.cookie_header())
            .send()
            .await
            .map_err(Error::unreachable)?;
        self.absorb(response.headers());
        let value = parse_body(&response.text().await.map_err(Error::unreachable)?)?;
        let data = value.get("data").unwrap_or(&Value::Null);
        let keys = bilibili_api::Nav::from_json(data).wbi.ok_or_else(|| {
            Error::Unreadable("no signing keys in the navigation answer".to_owned())
        })?;
        self.device.set_wbi(keys.clone(), now);
        Ok(keys)
    }

    fn device_ready(&self) -> bool {
        let now = rikka_types::unix_seconds();
        let attempted = self.device.attempted.load(Ordering::Relaxed);
        self.device.cookie("buvid3").is_some()
            && ((self.device.is_activated() && self.device.ticket_until() > now + TICKET_MARGIN)
                || now < attempted + TICKET_MARGIN)
    }

    async fn ensure_device(&self) {
        if self.device_ready() {
            return;
        }
        let _setup = self.device.setup.lock().await;
        if self.device_ready() {
            return;
        }
        if self.device.cookie("buvid3").is_none() {
            self.make_identity().await;
        }
        if !self.device.is_activated() {
            let payload = {
                use rand::RngExt;
                let random: [u8; 32] = rand::rng().random();
                activation_payload(&random)
            };
            match self.body_raw(&Request::activate(&payload)).await {
                Ok(_) => self.device.mark_activated(),
                Err(error) => tracing::debug!("bilibili device activation failed: {error}"),
            }
        }
        if self.device.ticket_until() <= rikka_types::unix_seconds() + TICKET_MARGIN {
            self.renew_ticket().await;
        }
        self.device
            .attempted
            .store(rikka_types::unix_seconds(), Ordering::Relaxed);
    }

    async fn body_raw(&self, request: &Request) -> Result<Value> {
        let value = parse_body(&self.text_once(request).await?)?;
        envelope(&value).cloned()
    }

    async fn make_identity(&self) {
        let now_ms = rikka_types::unix_millis();
        let mut cookies = vec![
            ("b_nut".to_owned(), (now_ms / 1000).to_string()),
            ("_uuid".to_owned(), device_uuid(now_ms)),
        ];
        match self.body_raw(&Request::finger()).await {
            Ok(data) => {
                for (key, name) in [("b_3", "buvid3"), ("b_4", "buvid4")] {
                    if let Some(value) = data
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|value| !value.is_empty())
                    {
                        cookies.push((name.to_owned(), value.to_owned()));
                    }
                }
            }
            Err(error) => tracing::debug!("bilibili device fingerprint failed: {error}"),
        }
        if !cookies.iter().any(|(name, _)| name == "buvid3") {
            let made = bilibili_api::sign::uuid_v4().to_uppercase();
            cookies.push((
                "buvid3".to_owned(),
                format!("{made}{:05}infoc", now_ms % 100_000),
            ));
        }
        self.device.set_cookies(cookies);
    }

    async fn renew_ticket(&self) {
        let now = rikka_types::unix_seconds();
        match self.body_raw(&Request::ticket(now)).await {
            Ok(data) => {
                let ticket = data
                    .get("ticket")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let created = data
                    .get("created_at")
                    .and_then(Value::as_u64)
                    .unwrap_or(now);
                let ttl = data.get("ttl").and_then(Value::as_u64).unwrap_or_default();
                if !ticket.is_empty() {
                    self.device.set_ticket(ticket.to_owned(), created + ttl);
                }
                let nav = data.get("nav").unwrap_or(&Value::Null);
                let img = nav.get("img").and_then(Value::as_str).unwrap_or_default();
                let sub = nav.get("sub").and_then(Value::as_str).unwrap_or_default();
                if let Some(keys) = bilibili_api::sign::WbiKeys::from_urls(img, sub) {
                    self.device.set_wbi(keys, now);
                }
            }
            Err(error) => tracing::debug!("bilibili ticket failed: {error}"),
        }
    }
}
