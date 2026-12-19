use std::ops::Range;
use std::time::Duration;

use rikka_innertube::Walk;
use rikka_net::Url;
use serde_json::Value;

use crate::model::{ChannelId, PlaylistId, VideoId};

const REDIRECT: &str = "https://www.youtube.com/redirect";

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rich {
    pub text: String,
    pub links: Vec<Link>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Link {
    pub range: Range<usize>,
    pub target: Target,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Url(String),
    Video { id: VideoId, at: Option<Duration> },
    Short(VideoId),
    Channel(ChannelId),
    Playlist(PlaylistId),
    Search(String),
}

impl Target {
    #[must_use]
    pub fn from_url(text: &str) -> Option<Target> {
        let url = Url::parse(text.trim()).ok()?;
        let host = url
            .host_str()?
            .trim_start_matches("www.")
            .trim_start_matches("m.");
        let query = |key: &str| {
            url.query_pairs()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value.into_owned())
        };
        let at = query("t")
            .and_then(|time| time.trim_end_matches('s').parse::<u64>().ok())
            .map(Duration::from_secs);
        let mut path = url.path_segments()?.filter(|segment| !segment.is_empty());
        let video = |id: &str| Target::Video {
            id: VideoId::new(id),
            at,
        };
        match host {
            "youtu.be" => Some(video(path.next()?)),
            "youtube.com" | "music.youtube.com" => match path.next()? {
                "watch" => Some(video(&query("v")?)),
                "shorts" => Some(Target::Short(VideoId::new(path.next()?))),
                "live" | "embed" => Some(video(path.next()?)),
                "playlist" => Some(Target::Playlist(PlaylistId::new(query("list")?))),
                "channel" => Some(Target::Channel(ChannelId::new(path.next()?))),
                "results" => Some(Target::Search(query("search_query")?)),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Rich {
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Rich {
        Rich {
            text: text.into(),
            links: Vec::new(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    pub(crate) fn from_attributed(node: &Value) -> Option<Rich> {
        let text = node.text_at(&["content"])?.to_owned();
        let links = node
            .list(&["commandRuns"])
            .iter()
            .filter_map(|run| {
                let start = run.at(&["startIndex"])?.as_u64()? as usize;
                let length = run.at(&["length"])?.as_u64()? as usize;
                let range = byte_range(&text, start..start + length)?;
                let target = target(
                    run.at(&["onTap", "innertubeCommand"])?,
                    &text[range.clone()],
                )?;
                Some(Link { range, target })
            })
            .collect();
        Some(Rich { text, links })
    }

    pub(crate) fn from_runs(node: &Value) -> Option<Rich> {
        if let Some(text) = node.text_at(&["simpleText"]) {
            return Some(Rich::plain(text));
        }
        let runs = node.get("runs")?.as_array()?;
        let mut rich = Rich::default();
        for run in runs {
            let Some(piece) = run.text_at(&["text"]) else {
                continue;
            };
            let start = rich.text.len();
            rich.text.push_str(piece);
            if let Some(target) = run
                .get("navigationEndpoint")
                .and_then(|command| target(command, piece))
            {
                rich.links.push(Link {
                    range: start..rich.text.len(),
                    target,
                });
            }
        }
        Some(rich)
    }
}

fn target(command: &Value, label: &str) -> Option<Target> {
    if let Some(watch) = command.get("watchEndpoint") {
        let id = watch.text_at(&["videoId"])?;
        let at = watch
            .at(&["startTimeSeconds"])
            .and_then(Value::as_u64)
            .map(Duration::from_secs);
        return Some(Target::Video {
            id: VideoId::new(id),
            at,
        });
    }
    if let Some(id) = command.text_at(&["reelWatchEndpoint", "videoId"]) {
        return Some(Target::Video {
            id: VideoId::new(id),
            at: None,
        });
    }
    if let Some(browse) = command.text_at(&["browseEndpoint", "browseId"]) {
        if browse.starts_with("UC") {
            return Some(Target::Channel(ChannelId::new(browse)));
        }
        if let Some(playlist) = browse.strip_prefix("VL") {
            return Some(Target::Playlist(PlaylistId::new(playlist)));
        }
        if browse == "FEhashtag" {
            return Some(Target::Search(label.trim().to_owned()));
        }
    }
    if let Some(query) = command.text_at(&["searchEndpoint", "query"]) {
        return Some(Target::Search(query.to_owned()));
    }
    let url = command.text_at(&["urlEndpoint", "url"])?;
    Some(Target::Url(unwrap_redirect(url)))
}

fn unwrap_redirect(url: &str) -> String {
    if !url.starts_with(REDIRECT) {
        return absolute(url);
    }
    Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .query_pairs()
                .find(|(key, _)| key == "q")
                .map(|(_, value)| value.into_owned())
        })
        .unwrap_or_else(|| url.to_owned())
}

fn absolute(url: &str) -> String {
    match url.starts_with('/') {
        true => format!("https://www.youtube.com{url}"),
        false => url.to_owned(),
    }
}

fn byte_range(text: &str, units: Range<usize>) -> Option<Range<usize>> {
    let mut start = None;
    let mut counted = 0;
    for (byte, character) in text.char_indices() {
        if counted == units.start {
            start = Some(byte);
        }
        if counted == units.end {
            return Some(start?..byte);
        }
        counted += character.len_utf16();
    }
    if counted == units.start {
        start = Some(text.len());
    }
    (counted == units.end).then(|| start.map(|start| start..text.len()))?
}
