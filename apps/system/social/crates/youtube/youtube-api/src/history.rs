use std::sync::Arc;
use std::time::{Duration, Instant};

use rand::RngExt;
use rikka_innertube::{Client, Error, Identity, Innertube, Result, Walk, answered};
use rikka_net::Url;
use serde_json::json;

use crate::model::VideoId;
use crate::youtube::YouTube;

const NONCE: usize = 16;
const NONCE_ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const STATS_HOST: &str = "s.youtube.com";
const ORIGIN: &str = "https://www.youtube.com";

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: Duration,
    pub to: Duration,
    pub playing: bool,
    pub last: bool,
}

#[derive(Debug)]
pub struct Tracker {
    tube: Arc<Innertube>,
    video: VideoId,
    playback: Url,
    watchtime: Url,
    nonce: String,
    length: Duration,
    began: Instant,
}

impl YouTube {
    pub async fn track(&self, video: &VideoId, at: Duration) -> Result<Tracker> {
        let tube = Arc::clone(self.innertube());
        let answer = tube
            .post(
                "player",
                Client::Web,
                json!({ "videoId": video.as_str(), "contentCheckOk": true, "racyCheckOk": true }),
                Identity::Account,
            )
            .await?;
        let url = |key: &str| -> Result<Url> {
            let base = answer
                .text_at(&["playbackTracking", key, "baseUrl"])
                .ok_or_else(|| Error::Missing(format!("{key} of {video}")))?;
            let mut url = Url::parse(base).map_err(|error| Error::Unreadable(error.to_string()))?;
            if url.host_str() == Some(STATS_HOST) {
                url.set_host(Some("www.youtube.com"))
                    .map_err(|error| Error::Unreadable(error.to_string()))?;
            }
            match url.scheme() == "https"
                && url
                    .host_str()
                    .is_some_and(|host| host == "youtube.com" || host.ends_with(".youtube.com"))
            {
                true => Ok(url),
                false => Err(Error::Unreadable(format!("unexpected stats host in {key}"))),
            }
        };
        let tracker = Tracker {
            playback: url("videostatsPlaybackUrl")?,
            watchtime: url("videostatsWatchtimeUrl")?,
            length: answer
                .text_at(&["videoDetails", "lengthSeconds"])
                .and_then(|seconds| seconds.parse().ok())
                .map(Duration::from_secs)
                .unwrap_or_default(),
            nonce: nonce(),
            video: video.clone(),
            began: Instant::now(),
            tube,
        };
        tracker
            .ping(
                &tracker.playback,
                &[
                    ("cmt", seconds(at)),
                    ("rtn", "0".to_owned()),
                    ("state", "playing".to_owned()),
                ],
            )
            .await?;
        Ok(tracker)
    }
}

impl Tracker {
    pub async fn watched(&self, stretch: Stretch) -> Result<()> {
        let since = self.began.elapsed().as_secs().max(1).to_string();
        let mut fields = vec![
            ("cmt", seconds(stretch.to)),
            ("st", seconds(stretch.from)),
            ("et", seconds(stretch.to)),
            (
                "state",
                match stretch.playing {
                    true => "playing",
                    false => "paused",
                }
                .to_owned(),
            ),
            ("rtn", since.clone()),
            ("rti", since),
            ("idpj", "-1".to_owned()),
            ("ldpj", "-1".to_owned()),
        ];
        if stretch.last {
            fields.push(("final", "1".to_owned()));
        }
        self.ping(&self.watchtime, &fields).await
    }

    async fn ping(&self, base: &Url, fields: &[(&str, String)]) -> Result<()> {
        let mut url = base.clone();
        let common = [
            ("ver", "2".to_owned()),
            ("cpn", self.nonce.clone()),
            ("c", Client::Web.name().to_owned()),
            ("cver", Client::Web.version().to_owned()),
            ("fs", "0".to_owned()),
            ("volume", "100".to_owned()),
            ("muted", "0".to_owned()),
            ("lact", "1200".to_owned()),
            ("len", seconds(self.length)),
            ("rt", seconds(self.began.elapsed())),
        ];
        let replaced: Vec<&str> = common.iter().chain(fields).map(|(key, _)| *key).collect();
        let kept: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(key, _)| !replaced.contains(&key.as_ref()))
            .map(|(key, value)| (key.into_owned(), value.into_owned()))
            .collect();
        url.query_pairs_mut()
            .clear()
            .extend_pairs(kept)
            .extend_pairs(
                common
                    .iter()
                    .chain(fields)
                    .map(|(key, value)| (*key, value.as_str())),
            );
        let request = self
            .tube
            .http()
            .get(url.as_str())
            .header("User-Agent", Client::Web.agent())
            .header("Origin", ORIGIN)
            .header("Referer", self.video.watch_url());
        let request = self.tube.identify(request, ORIGIN, Identity::Account)?;
        answered(request, "watch history").await?;
        Ok(())
    }
}

fn nonce() -> String {
    let mut random = rand::rng();
    (0..NONCE)
        .map(|_| char::from(NONCE_ALPHABET[random.random_range(0..NONCE_ALPHABET.len())]))
        .collect()
}

fn seconds(duration: Duration) -> String {
    format!("{:.3}", duration.as_secs_f64())
}
