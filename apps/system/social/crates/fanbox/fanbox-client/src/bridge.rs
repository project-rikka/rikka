use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use fanbox_api::{Error, ORIGIN, Result};
use futures_util::StreamExt;
use pixiv_browser::{Browser, Page};
use rikka_net::header;
use rikka_sync::Mutex;
use rikka_web::{CloseReason, Event, Session, SessionSettings, World};
use serde_json::{Map, Value, json};

const READY: Duration = Duration::from_secs(45);
const ANSWER: Duration = Duration::from_secs(45);
const IDLE: Duration = Duration::from_secs(180);
const SESSION_COOKIE: &str = "FANBOXSESSID";
const COOKIE_SITE: &str = "https://downloads.fanbox.cc/";
const REFERER: &str = "https://www.fanbox.cc/";
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(600);

const FETCH: &str = r#"
const headers = { Accept: "application/json" };
const init = { credentials: "include", headers };
if (method === "POST") {
  let token = "";
  const read = (text) => {
    const found = /"?csrfToken"?\s*[:=]\s*["']([^"']+)["']/.exec(text);
    return found ? found[1] : "";
  };
  for (const meta of document.querySelectorAll('meta#metadata, meta[name="metadata"]')) {
    try {
      token = JSON.parse(meta.content).csrfToken || "";
    } catch (error) {}
    if (token) break;
  }
  if (!token) token = read(document.documentElement.innerHTML);
  if (!token) token = read(await (await fetch("/", { credentials: "include" })).text());
  headers["Content-Type"] = "application/json";
  headers["x-csrf-token"] = token;
  init.method = "POST";
  init.body = payload;
}
const response = await fetch(url, init);
return { status: response.status, body: await response.text() };
"#;

#[derive(Clone, Debug)]
pub(crate) struct Credentials {
    pub(crate) signed_in: bool,
    pub(crate) http: rikka_net::Client,
}

pub(crate) struct Bridge {
    browser: Browser,
    page: tokio::sync::Mutex<Option<Arc<Page>>>,
    credentials: Mutex<Option<Credentials>>,
    used: AtomicU64,
}

impl Bridge {
    pub(crate) fn new(browser: Browser) -> Bridge {
        Bridge {
            browser,
            page: tokio::sync::Mutex::new(None),
            credentials: Mutex::new(None),
            used: AtomicU64::new(0),
        }
    }

    pub(crate) async fn credentials(self: &Arc<Bridge>) -> Result<Credentials> {
        if let Some(known) = self.credentials.lock().clone() {
            return Ok(known);
        }
        let page = self.page().await?;
        let known = self.credentials.lock().clone();
        let gathered = match known {
            Some(known) => known,
            None => gather(&page).await?,
        };
        *self.credentials.lock() = Some(gathered.clone());
        self.rest();
        Ok(gathered)
    }

    pub(crate) fn forget_credentials(&self) {
        self.credentials.lock().take();
    }

    pub(crate) async fn get(self: &Arc<Bridge>, url: &str) -> Result<Value> {
        self.fetch(url, None).await
    }

    pub(crate) async fn post(self: &Arc<Bridge>, url: &str, body: &Value) -> Result<Value> {
        self.fetch(url, Some(body.to_string())).await
    }

    async fn fetch(self: &Arc<Bridge>, url: &str, payload: Option<String>) -> Result<Value> {
        let mut attempts = 0;
        let answer = loop {
            attempts += 1;
            let page = self.page().await?;
            match call(page.session(), url, payload.as_deref()).await {
                Ok(answer) => break answer,
                Err(error) if attempts < 2 => {
                    tracing::debug!("the FANBOX page failed, reopening it: {error}");
                    self.close(&page).await;
                }
                Err(error) => return Err(error),
            }
        };
        self.rest();
        let status = answer
            .get("status")
            .and_then(Value::as_u64)
            .and_then(|status| u16::try_from(status).ok())
            .unwrap_or_default();
        let body = answer
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !(200..300).contains(&status) {
            let error = Error::from_status(status, body);
            if error.is_signed_out() {
                self.forget_credentials();
            }
            return Err(error);
        }
        serde_json::from_str(body).map_err(Error::unreadable)
    }

    async fn page(&self) -> Result<Arc<Page>> {
        let mut page = self.page.lock().await;
        if let Some(open) = page.as_ref() {
            return Ok(Arc::clone(open));
        }
        let open = Arc::new(self.open().await?);
        *page = Some(Arc::clone(&open));
        Ok(open)
    }

    async fn close(&self, failed: &Arc<Page>) {
        let mut page = self.page.lock().await;
        if page.as_ref().is_some_and(|open| Arc::ptr_eq(open, failed)) {
            *page = None;
        }
    }

    async fn open(&self) -> Result<Page> {
        let page = self
            .browser
            .open(SessionSettings::new())
            .map_err(Error::unreachable)?;
        let session = page.session();
        let mut events = session
            .events()
            .ok_or_else(|| Error::Unreachable("the FANBOX page has no events".to_owned()))?;
        session.load(format!("{ORIGIN}/"));
        let ready = tokio::time::timeout(READY, async {
            while let Some(event) = events.next().await {
                match event {
                    Event::PageStopped { success: true }
                        if session.page().uri.starts_with(ORIGIN) =>
                    {
                        return Ok(());
                    }
                    Event::Closed(CloseReason::EngineExited) => {
                        return Err(Error::Unreachable("the browser engine stopped".to_owned()));
                    }
                    _ => {}
                }
            }
            Err(Error::Unreachable("the FANBOX page closed".to_owned()))
        })
        .await
        .map_err(|_| Error::Unreachable("the FANBOX page took too long to load".to_owned()))?;
        ready?;
        tokio::spawn(async move { while events.next().await.is_some() {} });
        let credentials = gather(&page).await?;
        *self.credentials.lock() = Some(credentials);
        Ok(page)
    }

    fn rest(self: &Arc<Bridge>) {
        let turn = self.used.fetch_add(1, Ordering::SeqCst) + 1;
        let bridge = Arc::downgrade(self);
        tokio::spawn(async move {
            tokio::time::sleep(IDLE).await;
            let Some(bridge) = bridge.upgrade() else {
                return;
            };
            if bridge.used.load(Ordering::SeqCst) == turn {
                let mut page = bridge.page.lock().await;
                if bridge.used.load(Ordering::SeqCst) == turn {
                    *page = None;
                }
            }
        });
    }
}

async fn call(session: &Session, url: &str, payload: Option<&str>) -> Result<Value> {
    let mut arguments = Map::new();
    arguments.insert("url".to_owned(), json!(url));
    arguments.insert(
        "method".to_owned(),
        json!(if payload.is_some() { "POST" } else { "GET" }),
    );
    arguments.insert("payload".to_owned(), json!(payload.unwrap_or_default()));
    tokio::time::timeout(ANSWER, session.call(FETCH, arguments, &World::Page))
        .await
        .map_err(|_| Error::Unreachable("FANBOX took too long to answer".to_owned()))?
        .map_err(Error::unreachable)
}

async fn gather(page: &Page) -> Result<Credentials> {
    let cookies = page
        .cookies(COOKIE_SITE)
        .await
        .map_err(Error::unreachable)?;
    let agent = page
        .session()
        .runtime()
        .user_agent()
        .await
        .map_err(Error::unreachable)?;
    let cookie = cookies
        .iter()
        .map(|cookie| format!("{}={}", cookie.name, cookie.value))
        .collect::<Vec<_>>()
        .join("; ");
    let http = rikka_net::Client::builder()
        .user_agent(&agent)
        .header(header::COOKIE, cookie.as_str())
        .header(header::REFERER, REFERER)
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(Error::unreachable)?;
    Ok(Credentials {
        signed_in: cookies
            .iter()
            .any(|cookie| cookie.name == SESSION_COOKIE && !cookie.value.is_empty()),
        http,
    })
}
