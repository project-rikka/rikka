use std::time::Duration;

use rikka_format::truncate;
use rikka_html::Document;
use rikka_net::{Client, HeaderMap, Response, RetryPolicy, StatusCode, Url, header};
use serde::Deserialize;

use super::{Found, Query, SearchKey};
use crate::error::{Error, Result};

const ENDPOINT: &str = "https://api.search.brave.com/res/v1/web/search";
const TOKEN: &str = "x-subscription-token";
const RESET: &str = "x-ratelimit-reset";
const RESULTS: usize = 10;
const LONGEST_EXCERPT: usize = 300;
const LONGEST_QUERY: usize = 600;
const MOST_WORDS: usize = 75;
const ATTEMPTS: u32 = 4;
const SHORTEST_PAUSE: Duration = Duration::from_millis(500);
const LONGEST_PAUSE: Duration = Duration::from_secs(5);
const QUOTA_CODE: &str = "QUOTA_LIMITED";
const TOKEN_CODE: &str = "SUBSCRIPTION_TOKEN_INVALID";
const CHECKED_WITH: &str = "brave search";

#[derive(Debug)]
pub(crate) struct Brave {
    client: Client,
    endpoint: Url,
}

#[derive(Debug, Deserialize)]
struct Answer {
    #[serde(default)]
    web: Option<Section>,
}

#[derive(Debug, Deserialize)]
struct Section {
    #[serde(default)]
    results: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    url: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    page_age: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct Refusal {
    #[serde(default)]
    error: Reason,
}

#[derive(Debug, Default, Deserialize)]
struct Reason {
    #[serde(default)]
    code: String,
    #[serde(default)]
    detail: String,
}

enum Failure {
    Final(Error),
    Passing(Error, Duration),
}

impl Brave {
    pub(crate) fn new(client: Client, endpoint: Option<Url>) -> Brave {
        Brave {
            client,
            endpoint: endpoint
                .unwrap_or_else(|| Url::parse(ENDPOINT).expect("Brave's endpoint parses")),
        }
    }

    pub(crate) async fn check(&self, key: &SearchKey) -> Result<()> {
        self.ask(&Query::new(CHECKED_WITH), 1, key).await.map(drop)
    }

    pub(crate) async fn search(&self, query: &Query, key: &SearchKey) -> Result<Vec<Found>> {
        let words = query.words.as_str();
        if words.is_empty() {
            return Err(Error::Query("it is empty".to_owned()));
        }
        if words.chars().count() > LONGEST_QUERY || words.split(' ').count() > MOST_WORDS {
            return Err(Error::Query(format!(
                "it is over {LONGEST_QUERY} characters or {MOST_WORDS} words"
            )));
        }
        let answer = self.ask(query, RESULTS, key).await?;
        let results = answer.web.map(|web| web.results).unwrap_or_default();
        Ok(results.into_iter().map(Found::from).collect())
    }

    async fn ask(&self, query: &Query, count: usize, key: &SearchKey) -> Result<Answer> {
        let mut attempt = 1;
        loop {
            let (error, pause) = match self.once(query, count, key).await {
                Ok(answer) => return Ok(answer),
                Err(Failure::Final(error)) => return Err(error),
                Err(Failure::Passing(error, pause)) => (error, pause),
            };
            if attempt == ATTEMPTS {
                return Err(error);
            }
            let pause = pause.max(SHORTEST_PAUSE * attempt).min(LONGEST_PAUSE);
            tracing::debug!(%error, attempt, ?pause, "searching again");
            tokio::time::sleep(pause).await;
            attempt += 1;
        }
    }

    async fn once(&self, query: &Query, count: usize, key: &SearchKey) -> Result<Answer, Failure> {
        let count = count.to_string();
        let mut parameters = vec![
            ("q", query.words.as_str()),
            ("count", count.as_str()),
            ("result_filter", "web"),
            ("text_decorations", "false"),
        ];
        if let Some(freshness) = query.freshness {
            parameters.push(("freshness", freshness.code()));
        }
        let response = self
            .client
            .get(self.endpoint.clone())
            .query(&parameters)
            .header(header::ACCEPT, "application/json")
            .header(TOKEN, key.expose())
            .retry(RetryPolicy::never())
            .send()
            .await
            .map_err(unreached)?;
        if !response.is_success() {
            return Err(refused(response).await);
        }
        response.json().await.map_err(unreached)
    }
}

impl From<Entry> for Found {
    fn from(entry: Entry) -> Found {
        Found {
            title: plain(&entry.title),
            address: entry.url,
            published: entry
                .page_age
                .and_then(|age| age.get(..10).map(str::to_owned)),
            excerpt: truncate(
                &plain(&entry.description.unwrap_or_default()),
                LONGEST_EXCERPT,
            )
            .into_owned(),
        }
    }
}

fn unreached(error: rikka_net::Error) -> Failure {
    let failed = Error::Search(error.to_string());
    match error.is_transient() {
        true => Failure::Passing(failed, Duration::ZERO),
        false => Failure::Final(failed),
    }
}

async fn refused(response: Response) -> Failure {
    let status = response.status();
    let resets = resets(response.headers());
    let body = response.bytes().await.unwrap_or_default();
    let reason = serde_json::from_slice::<Refusal>(&body)
        .unwrap_or_default()
        .error;
    match status {
        StatusCode::TOO_MANY_REQUESTS if reason.code == QUOTA_CODE => {
            Failure::Final(Error::QuotaSpent {
                resets: resets.get(1).copied(),
            })
        }
        StatusCode::TOO_MANY_REQUESTS => {
            Failure::Passing(Error::Limited, resets.first().copied().unwrap_or_default())
        }
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Failure::Final(Error::KeyRefused),
        _ if reason.code == TOKEN_CODE => Failure::Final(Error::KeyRefused),
        _ if status.is_server_error() => Failure::Passing(
            Error::Search(format!("Brave answered {status}")),
            Duration::ZERO,
        ),
        _ if reason.detail.is_empty() => {
            Failure::Final(Error::Search(format!("Brave answered {status}")))
        }
        _ => Failure::Final(Error::Query(reason.detail)),
    }
}

fn resets(headers: &HeaderMap) -> Vec<Duration> {
    headers
        .get(RESET)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .split(',')
        .filter_map(|seconds| seconds.trim().parse().ok())
        .map(Duration::from_secs)
        .collect()
}

fn plain(markup: &str) -> String {
    Document::parse(markup)
        .text()
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ")
}
