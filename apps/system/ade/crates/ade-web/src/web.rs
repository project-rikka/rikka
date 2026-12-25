use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rikka_net::{Client, ClientBuilder, RetryPolicy, Url};

use crate::error::Result;
use crate::read::{Page, Pages, PdfTools, Room};
use crate::recent::Recent;
use crate::search::{Brave, Found, Query, SearchKey};

const USER_AGENT: &str = concat!(
    "Mozilla/5.0 (compatible; Rikka-ADE/",
    env!("CARGO_PKG_VERSION"),
    "; +https://rikka.sh)"
);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);
const WHOLE_TIMEOUT: Duration = Duration::from_secs(120);
const RETRIES: u32 = 2;
const LONGEST_RETRY_AFTER: Duration = Duration::from_secs(10);

/// Reads web pages and searches the web. Clones share their caches.
#[derive(Clone, Debug)]
pub struct Web {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    pages: Pages,
    brave: Brave,
    searches: Recent<Query, Arc<[Found]>>,
}

impl Web {
    #[must_use]
    pub fn new() -> Web {
        Web::builder().build()
    }

    pub fn builder() -> WebBuilder {
        WebBuilder {
            client: Client::builder().public_addresses_only(),
            search_endpoint: None,
            pdf_tools: None,
        }
    }

    /// Reads the page at `address`, keeping its text and its original in the existing `folder`.
    pub async fn read(&self, address: &str, folder: &Path, room: Room) -> Result<Arc<Page>> {
        self.inner.pages.read(address, folder, room).await
    }

    pub async fn search(&self, query: Query) -> Result<Arc<[Found]>> {
        if let Some(found) = self.inner.searches.get(&query) {
            return Ok(found);
        }
        let key = SearchKey::kept().await?;
        let found: Arc<[Found]> = self.inner.brave.search(&query, &key).await?.into();
        self.inner.searches.keep(query, Arc::clone(&found));
        Ok(found)
    }

    /// Whether Brave Search accepts `key`, asked with one search.
    pub async fn check(&self, key: &SearchKey) -> Result<()> {
        self.inner.brave.check(key).await
    }
}

impl Default for Web {
    fn default() -> Web {
        Web::new()
    }
}

#[derive(Debug)]
#[must_use]
pub struct WebBuilder {
    client: ClientBuilder,
    search_endpoint: Option<Url>,
    pdf_tools: Option<PathBuf>,
}

impl WebBuilder {
    /// Replaces the client that reaches public addresses only.
    pub fn client(mut self, client: ClientBuilder) -> Self {
        self.client = client;
        self
    }

    pub fn search_endpoint(mut self, endpoint: Url) -> Self {
        self.search_endpoint = Some(endpoint);
        self
    }

    /// The folder of Poppler's programs, instead of the shipped one.
    pub fn pdf_tools(mut self, folder: impl Into<PathBuf>) -> Self {
        self.pdf_tools = Some(folder.into());
        self
    }

    #[must_use]
    pub fn build(self) -> Web {
        let client = self
            .client
            .user_agent(USER_AGENT)
            .connect_timeout(CONNECT_TIMEOUT)
            .read_timeout(SILENCE_TIMEOUT)
            .timeout(WHOLE_TIMEOUT)
            .retry(
                RetryPolicy::new()
                    .max_retries(RETRIES)
                    .max_retry_after(LONGEST_RETRY_AFTER),
            )
            .build()
            .expect("the web client's TLS backend starts");
        Web {
            inner: Arc::new(Inner {
                pages: Pages::new(client.clone(), PdfTools::new(self.pdf_tools)),
                brave: Brave::new(client, self.search_endpoint),
                searches: Recent::new(),
            }),
        }
    }
}
