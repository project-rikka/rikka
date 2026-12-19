use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use fanbox_api::{
    Article, Comment, Creator, Cursor, Error, Found, Notice, Page, Plan, Post, PostId, Result,
    endpoint, parse,
};
use pixiv_browser::Browser;
use rikka_net::{Bytes, Overwrite};
use serde_json::Value;
use tokio::runtime::{Handle, Runtime};

use crate::bridge::Bridge;

const WORKERS: usize = 2;
const MOST_PICTURE: usize = 256 * 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Feed {
    Home,
    Supporting,
    Creator(String),
}

#[derive(Clone)]
pub struct Client {
    bridge: Arc<Bridge>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Client").finish_non_exhaustive()
    }
}

fn handle() -> Handle {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(WORKERS)
                .thread_name("rikka-fanbox")
                .enable_all()
                .build()
                .expect("failed to start rikka-fanbox runtime")
        })
        .handle()
        .clone()
}

async fn run<T, F>(work: F) -> Result<T>
where
    F: Future<Output = Result<T>> + Send + 'static,
    T: Send + 'static,
{
    handle().spawn(work).await.map_err(|_| Error::Cancelled)?
}

impl Client {
    #[must_use]
    pub fn new(browser: Browser) -> Client {
        Client {
            bridge: Arc::new(Bridge::new(browser)),
        }
    }

    async fn get(&self, url: String) -> Result<Value> {
        let bridge = Arc::clone(&self.bridge);
        run(async move { bridge.get(&url).await }).await
    }

    async fn post(&self, request: endpoint::Post) -> Result<()> {
        let bridge = Arc::clone(&self.bridge);
        run(async move { bridge.post(&request.url, &request.body).await.map(drop) }).await
    }

    pub async fn signed_in(&self) -> Result<bool> {
        let bridge = Arc::clone(&self.bridge);
        bridge.forget_credentials();
        run(async move { Ok(bridge.credentials().await?.signed_in) }).await
    }

    pub async fn posts(&self, feed: Feed, cursor: Option<Cursor>) -> Result<Page<Post>> {
        let cursor = match (cursor, &feed) {
            (Some(cursor), _) => cursor,
            (None, Feed::Home) => Cursor(vec![endpoint::home()]),
            (None, Feed::Supporting) => Cursor(vec![endpoint::supporting()]),
            (None, Feed::Creator(creator)) => {
                let pages =
                    parse::creator_pages(&self.get(endpoint::creator_pages(creator)).await?)?;
                if pages.is_empty() {
                    return Ok(Page::default());
                }
                Cursor(pages)
            }
        };
        let Some((url, rest)) = cursor.split() else {
            return Ok(Page::default());
        };
        let mut page = parse::posts(&self.get(url).await?)?;
        if rest.is_some() {
            page.next = rest;
        }
        Ok(page)
    }

    pub async fn article(&self, id: PostId) -> Result<Article> {
        parse::article(&self.get(endpoint::article(&id)).await?)
    }

    pub async fn comments(&self, id: PostId, cursor: Option<Cursor>) -> Result<Page<Comment>> {
        let url = match cursor.as_ref().and_then(Cursor::split) {
            Some((url, _)) => url,
            None => endpoint::comments(&id),
        };
        parse::comments(&self.get(url).await?)
    }

    pub async fn creator(&self, creator: String) -> Result<Creator> {
        parse::creator(&self.get(endpoint::creator(&creator)).await?)
    }

    pub async fn plans(&self, creator: String) -> Result<Vec<Plan>> {
        parse::plans(&self.get(endpoint::plans(&creator)).await?)
    }

    pub async fn supported_plans(&self) -> Result<Vec<Plan>> {
        parse::plans(&self.get(endpoint::supported_plans()).await?)
    }

    pub async fn followed_creators(&self) -> Result<Vec<Creator>> {
        parse::creators(&self.get(endpoint::followed_creators()).await?)
    }

    pub async fn recommended_creators(&self) -> Result<Vec<Creator>> {
        parse::creators(&self.get(endpoint::recommended_creators()).await?)
    }

    pub async fn search_creators(&self, query: String, page: u32) -> Result<Found> {
        parse::found_creators(&self.get(endpoint::search_creators(&query, page)).await?)
    }

    pub async fn notices(&self, page: u32) -> Result<Page<Notice>> {
        parse::notices(&self.get(endpoint::notices(page)).await?)
    }

    pub async fn unread_notices(&self) -> Result<u32> {
        parse::unread(&self.get(endpoint::unread_notices()).await?)
    }

    pub async fn like(&self, id: PostId) -> Result<()> {
        self.post(endpoint::like(&id)).await
    }

    pub async fn follow(&self, user: String, follow: bool) -> Result<()> {
        match follow {
            true => self.post(endpoint::follow(&user)).await,
            false => self.post(endpoint::unfollow(&user)).await,
        }
    }

    pub async fn comment(
        &self,
        id: PostId,
        body: String,
        reply_to: Option<(String, String)>,
    ) -> Result<()> {
        let parent = reply_to
            .as_ref()
            .map(|(root, parent)| (root.as_str(), parent.as_str()));
        self.post(endpoint::add_comment(&id, &body, parent)).await
    }

    pub async fn delete_comment(&self, comment: String) -> Result<()> {
        self.post(endpoint::delete_comment(&comment)).await
    }

    pub async fn picture(&self, url: String) -> Result<Bytes> {
        let bridge = Arc::clone(&self.bridge);
        run(async move {
            let http = bridge.credentials().await?.http;
            let response = http
                .get(url.as_str())
                .send()
                .await
                .map_err(Error::unreachable)?;
            let status = response.status().as_u16();
            if !(200..300).contains(&status) {
                if matches!(status, 401 | 403) {
                    bridge.forget_credentials();
                }
                return Err(Error::from_status(status, ""));
            }
            response
                .bytes_limited(MOST_PICTURE)
                .await
                .map_err(Error::unreachable)
        })
        .await
    }

    pub async fn download(&self, url: String, path: PathBuf) -> Result<PathBuf> {
        let bridge = Arc::clone(&self.bridge);
        run(async move {
            let http = bridge.credentials().await?.http;
            if let Some(folder) = path.parent() {
                make_folder(folder)?;
            }
            http.download(url.as_str(), &path)
                .overwrite(Overwrite::Replace)
                .start()
                .await
                .map(|summary| summary.path)
                .map_err(Error::unreachable)
        })
        .await
    }
}

fn make_folder(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder)
        .map_err(|error| Error::Storage(format!("{}: {error}", folder.display())))
}
