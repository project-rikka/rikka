use std::time::{Duration, Instant};

use rikka_innertube::{Client, Identity, Innertube, Walk, answered};
use serde_json::{Value, json};
use youtube_api::VideoId;

use crate::error::{Error, Result};
use crate::hls::Master;

const PLAYABLE: &str = "OK";
const SIGN_IN_WANTED: &str = "LOGIN_REQUIRED";
const OFFLINE: &str = "LIVE_STREAM_OFFLINE";
const LEAST_LIFETIME: Duration = Duration::from_secs(60);
const DEFAULT_LIFETIME: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Clone, Debug)]
pub struct Streams {
    pub video: VideoId,
    pub title: String,
    pub author: String,
    pub length: Option<Duration>,
    pub live: bool,
    pub master: Master,
    fetched: Instant,
    lifetime: Duration,
}

impl Streams {
    #[must_use]
    pub fn is_stale(&self) -> bool {
        self.fetched.elapsed() + LEAST_LIFETIME >= self.lifetime
    }
}

pub async fn resolve(tube: &Innertube, video: &VideoId) -> Result<Streams> {
    match from_client(tube, video, Client::VisionOs).await {
        Ok(streams) => Ok(streams),
        Err(first @ (Error::Upcoming(_) | Error::Unplayable(_))) => Err(first),
        Err(first) => {
            tracing::debug!("visionOS refused {video}, trying iOS: {first}");
            from_client(tube, video, Client::Ios)
                .await
                .map_err(|second| match second {
                    Error::Tube(_) | Error::NoStream(_) => first,
                    other => other,
                })
        }
    }
}

async fn from_client(tube: &Innertube, video: &VideoId, client: Client) -> Result<Streams> {
    let visitor = match client {
        Client::VisionOs => tube.visitor().await,
        Client::Web | Client::Music | Client::Ios => None,
    };
    let mut answer = player(tube, video, client, visitor.as_deref()).await?;
    if status(&answer) == SIGN_IN_WANTED
        && let Some(issued) = answer
            .text_at(&["responseContext", "visitorData"])
            .map(str::to_owned)
    {
        if client == Client::VisionOs {
            tube.adopt_visitor(issued.clone());
        }
        answer = player(tube, video, client, Some(&issued)).await?;
    }
    playable(&answer)?;
    let manifest = answer
        .text_at(&["streamingData", "hlsManifestUrl"])
        .ok_or_else(|| Error::NoStream(video.to_string()))?;
    let request = tube
        .http()
        .get(manifest)
        .header("User-Agent", client.agent());
    let playlist = answered(request, &format!("the manifest of {video}"))
        .await?
        .text()
        .await
        .map_err(rikka_innertube::Error::unreachable)?;
    let master = Master::parse(&playlist);
    if master.variants.is_empty() {
        return Err(Error::NoStream(video.to_string()));
    }
    let details = answer.get("videoDetails");
    let live = details
        .and_then(|details| details.at(&["isLive"]))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    Ok(Streams {
        video: video.clone(),
        title: details
            .and_then(|details| details.text_at(&["title"]))
            .unwrap_or_default()
            .to_owned(),
        author: details
            .and_then(|details| details.text_at(&["author"]))
            .unwrap_or_default()
            .to_owned(),
        length: details
            .and_then(|details| details.text_at(&["lengthSeconds"]))
            .and_then(|seconds| seconds.parse::<u64>().ok())
            .filter(|seconds| *seconds > 0 && !live)
            .map(Duration::from_secs),
        live,
        master,
        fetched: Instant::now(),
        lifetime: answer
            .text_at(&["streamingData", "expiresInSeconds"])
            .and_then(|seconds| seconds.parse().ok())
            .map_or(DEFAULT_LIFETIME, Duration::from_secs),
    })
}

async fn player(
    tube: &Innertube,
    video: &VideoId,
    client: Client,
    visitor: Option<&str>,
) -> Result<Value> {
    Ok(tube
        .post(
            "player",
            client,
            json!({
                "videoId": video.as_str(),
                "contentCheckOk": true,
                "racyCheckOk": true,
            }),
            Identity::Guest(visitor),
        )
        .await?)
}

fn status(answer: &Value) -> &str {
    answer
        .text_at(&["playabilityStatus", "status"])
        .unwrap_or("UNKNOWN")
}

fn playable(answer: &Value) -> Result<()> {
    let status = status(answer);
    if status == PLAYABLE {
        return Ok(());
    }
    let reason = answer
        .at(&["playabilityStatus", "reason"])
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| {
            answer.at(&["playabilityStatus"]).and_then(|status| {
                status.message(&["errorScreen", "playerErrorMessageRenderer", "reason"])
            })
        })
        .unwrap_or_else(|| status.to_owned());
    Err(match status {
        SIGN_IN_WANTED => Error::Restricted(reason),
        OFFLINE => Error::Upcoming(reason),
        _ => Error::Unplayable(reason),
    })
}
