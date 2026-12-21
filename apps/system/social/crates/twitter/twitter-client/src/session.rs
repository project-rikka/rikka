use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rikka_account_book::FolderSecret;
use rikka_net::{
    Client as Http, HeaderMap, Method as HttpMethod, RequestBuilder, Response, header,
};
use rikka_sync::Mutex;
use serde_json::Value;
use twitter_core::{CSRF_TOKEN, Cookies, Error, Result};
use twitter_web::{
    CSRF_MISMATCH, FormRequest, GraphqlRequest, HOME_URL, Method, Transaction, entry_script,
    graphql_failure, sign_module_import, static_imports, status_failure,
};

pub(crate) const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/142.0.0.0 Safari/537.36";
const BEARER: &str = "Bearer AAAAAAAAAAAAAAAAAAAAANRILgAAAAAAnNwIzUejRCOuH5E6I8xnZz4puTs%3D1Zv7ttfk8LF81IUq16cHjhLTvJu4FA33AGWWjCpTnA";
const TRANSACTION_LIFETIME: Duration = Duration::from_secs(60 * 60);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(300);

pub(crate) enum Payload {
    Empty,
    Json(Value),
    Form(Vec<(String, String)>),
    Multipart(rikka_net::Form),
}

pub(crate) struct Session {
    http: Http,
    cookies: Mutex<Cookies>,
    secret: Option<FolderSecret>,
    language: String,
    transaction: tokio::sync::Mutex<Option<(Transaction, Instant)>>,
}

impl Session {
    pub(crate) fn new(
        cookies: Cookies,
        secret: Option<FolderSecret>,
        language: &str,
    ) -> Result<Session> {
        let http = Http::builder()
            .user_agent(USER_AGENT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(Error::unreachable)?;
        Ok(Session {
            http,
            cookies: Mutex::new(cookies),
            secret,
            language: language.to_owned(),
            transaction: tokio::sync::Mutex::new(None),
        })
    }

    pub(crate) fn cookies(&self) -> Cookies {
        self.cookies.lock().clone()
    }

    pub(crate) async fn graphql(&self, request: &GraphqlRequest) -> Result<Value> {
        let method = match request.method() {
            Method::Get => HttpMethod::GET,
            Method::Post => HttpMethod::POST,
        };
        let url = request.url();
        let body = request.body().map_or(Payload::Empty, Payload::Json);
        let value = self.send(method, &url, body).await?;
        match graphql_failure(&value) {
            Some(error) => Err(error),
            None => Ok(value),
        }
    }

    pub(crate) async fn form(&self, request: &FormRequest) -> Result<Value> {
        self.send(
            HttpMethod::POST,
            &request.url,
            Payload::Form(request.form.clone()),
        )
        .await
    }

    pub(crate) async fn post_json(&self, url: &str, body: Value) -> Result<Value> {
        self.send(HttpMethod::POST, url, Payload::Json(body)).await
    }

    pub(crate) async fn get(&self, url: &str) -> Result<Value> {
        self.send(HttpMethod::GET, url, Payload::Empty).await
    }

    pub(crate) async fn post_empty(&self, url: &str) -> Result<Value> {
        self.send(HttpMethod::POST, url, Payload::Empty).await
    }

    pub(crate) async fn bytes(&self, url: &str) -> Result<Vec<u8>> {
        let response = self
            .authorized(self.http.get(url), None)
            .timeout(UPLOAD_TIMEOUT)
            .send()
            .await
            .map_err(Error::unreachable)?;
        let status = response.status();
        self.absorb(response.headers());
        let body = response.bytes().await.map_err(Error::unreachable)?;
        if !status.is_success() {
            return Err(status_failure(status.as_u16(), &body, None));
        }
        Ok(body.to_vec())
    }

    pub(crate) async fn upload(&self, url: &str, form: rikka_net::Form) -> Result<Value> {
        self.send(HttpMethod::POST, url, Payload::Multipart(form))
            .await
    }

    async fn send(&self, method: HttpMethod, url: &str, payload: Payload) -> Result<Value> {
        let payload = match payload {
            Payload::Multipart(form) => {
                return self.attempt(&method, url, Payload::Multipart(form)).await;
            }
            other => other,
        };
        let replay = match &payload {
            Payload::Empty => Payload::Empty,
            Payload::Json(value) => Payload::Json(value.clone()),
            Payload::Form(form) => Payload::Form(form.clone()),
            Payload::Multipart(_) => Payload::Empty,
        };
        let before = self.csrf();
        match self.attempt(&method, url, payload).await {
            Err(Error::Refused { code, .. }) if code == CSRF_MISMATCH && self.csrf() != before => {
                self.attempt(&method, url, replay).await
            }
            Err(Error::Missing(detail)) if detail.is_empty() => {
                *self.transaction.lock().await = None;
                self.attempt(&method, url, replay).await
            }
            other => other,
        }
    }

    async fn attempt(&self, method: &HttpMethod, url: &str, payload: Payload) -> Result<Value> {
        let path = url
            .split_once("://")
            .and_then(|(_, rest)| rest.find('/').map(|slash| &rest[slash..]))
            .unwrap_or("/");
        let path = path.split('?').next().unwrap_or(path);
        let transaction = self.transaction_id(method.as_str(), path).await;
        let builder = self.authorized(self.http.request(method.clone(), url), transaction);
        let builder = match payload {
            Payload::Empty => builder,
            Payload::Json(value) => builder.json(&value),
            Payload::Form(form) => builder.form(&form),
            Payload::Multipart(form) => builder.multipart(form).timeout(UPLOAD_TIMEOUT),
        };
        let response = builder.send().await.map_err(Error::unreachable)?;
        self.finish(response).await
    }

    fn csrf(&self) -> Option<String> {
        self.cookies.lock().get(CSRF_TOKEN).map(str::to_owned)
    }

    fn authorized(&self, builder: RequestBuilder, transaction: Option<String>) -> RequestBuilder {
        let (cookie, csrf) = {
            let cookies = self.cookies.lock();
            (cookies.header(), cookies.get(CSRF_TOKEN).map(str::to_owned))
        };
        let mut builder = builder
            .header(header::AUTHORIZATION, BEARER)
            .header(header::COOKIE, cookie)
            .header("x-twitter-auth-type", "OAuth2Session")
            .header("x-twitter-active-user", "yes")
            .header("x-twitter-client-language", self.language.as_str())
            .header(header::REFERER, "https://x.com/")
            .header(header::ORIGIN, "https://x.com")
            .header(header::ACCEPT, "*/*");
        if let Some(csrf) = csrf {
            builder = builder.header("x-csrf-token", csrf);
        }
        if let Some(transaction) = transaction {
            builder = builder.header("x-client-transaction-id", transaction);
        }
        builder
    }

    async fn finish(&self, response: Response) -> Result<Value> {
        let status = response.status();
        self.absorb(response.headers());
        let wait = rate_limit_wait(response.headers());
        let body = response.bytes().await.map_err(Error::unreachable)?;
        if !status.is_success() {
            return Err(status_failure(status.as_u16(), &body, wait));
        }
        if body.is_empty() {
            return Ok(Value::Null);
        }
        serde_json::from_slice(&body).map_err(Error::unreadable)
    }

    fn absorb(&self, headers: &HeaderMap) {
        let mut changed = false;
        {
            let mut cookies = self.cookies.lock();
            for value in headers.get_all(header::SET_COOKIE) {
                let Ok(value) = value.to_str() else {
                    continue;
                };
                let pair = value.split(';').next().unwrap_or_default();
                let Some((name, value)) = pair.split_once('=') else {
                    continue;
                };
                let (name, value) = (name.trim(), value.trim());
                if value.is_empty() || cookies.get(name) == Some(value) {
                    continue;
                }
                cookies.set(name, value);
                changed = true;
            }
        }
        if changed && let Some(secret) = &self.secret {
            let secret = secret.clone();
            let cookies = self.cookies();
            tokio::spawn(async move {
                if let Err(error) = secret.renew("X session", &cookies).await {
                    tracing::warn!("failed to keep rotated X cookies: {error}");
                }
            });
        }
    }

    async fn transaction_id(&self, method: &str, path: &str) -> Option<String> {
        let mut slot = self.transaction.lock().await;
        let stale = slot
            .as_ref()
            .is_none_or(|(_, made)| made.elapsed() > TRANSACTION_LIFETIME);
        if stale {
            match self.load_transaction().await {
                Ok(transaction) => *slot = Some((transaction, Instant::now())),
                Err(error) => {
                    tracing::warn!("failed to prepare transaction ids: {error}");
                    *slot = None;
                }
            }
        }
        let (transaction, _) = slot.as_ref()?;
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_millis() as u64);
        Some(transaction.id(method, path, now, rand::random()))
    }

    async fn load_transaction(&self) -> Result<Transaction> {
        let home = self.page(HOME_URL).await?;
        let entry = entry_script(&home).map_err(Error::unreadable)?;
        let entry_source = self.page(&entry).await?;
        let mut sign = None;
        for module in static_imports(&entry, &entry_source) {
            let source = self.page(&module).await?;
            if let Some(found) = sign_module_import(&module, &source) {
                sign = Some(found);
                break;
            }
        }
        let sign = sign.ok_or_else(|| Error::unreadable("no sign module"))?;
        let sign_source = self.page(&sign).await?;
        Transaction::from_sources(&home, &sign_source).map_err(Error::unreadable)
    }

    async fn page(&self, url: &str) -> Result<String> {
        self.http
            .get(url)
            .header(header::ACCEPT_LANGUAGE, "en-US,en;q=0.9")
            .header(header::REFERER, "https://x.com")
            .send()
            .await
            .map_err(Error::unreachable)?
            .error_for_status()
            .await
            .map_err(Error::unreachable)?
            .text()
            .await
            .map_err(Error::unreachable)
    }
}

fn rate_limit_wait(headers: &HeaderMap) -> Option<Duration> {
    let reset: u64 = headers
        .get("x-rate-limit-reset")?
        .to_str()
        .ok()?
        .parse()
        .ok()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    twitter_web::rate_limit_wait(Some(reset), now)
}
