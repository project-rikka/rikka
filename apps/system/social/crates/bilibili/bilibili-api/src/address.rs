use std::time::Duration;

use rikka_types::saturating_seconds;
use url::Url;

use crate::ids::{Aid, Bvid, FolderId, Mid, RoomId};
use crate::sign::encode_component;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Address {
    Home,
    Popular,
    Ranking,
    Live,
    Dynamics,
    Video {
        bvid: Bvid,
        part: Option<u32>,
        at: Option<Duration>,
    },
    User(Mid),
    Room(RoomId),
    Dynamic(String),
    Search(String),
    WatchLater,
    History,
    Favorites(Option<FolderId>),
    Messages,
    Chat(Mid),
    Notifications,
    Short(String),
}

const SHORT_HOSTS: [&str; 2] = ["b23.tv", "bili2233.cn"];

impl Address {
    #[must_use]
    pub fn video(bvid: Bvid) -> Address {
        Address::Video {
            bvid,
            part: None,
            at: None,
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Address> {
        let url = Url::parse(text.trim()).ok()?;
        if url.scheme() == "bilibili" {
            return app_link(&url);
        }
        if !matches!(url.scheme(), "http" | "https") {
            return None;
        }
        let host = url.host_str()?.to_ascii_lowercase();
        let host = host
            .strip_prefix("www.")
            .or_else(|| host.strip_prefix("m."))
            .unwrap_or(&host);
        let segments: Vec<&str> = url
            .path_segments()
            .map(|segments| segments.filter(|segment| !segment.is_empty()).collect())
            .unwrap_or_default();
        let query = |name: &str| {
            url.query_pairs()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.into_owned())
        };
        match host {
            "bilibili.com" => main_site(&segments, &query),
            "search.bilibili.com" => query("keyword")
                .filter(|keyword| !keyword.trim().is_empty())
                .map(Address::Search),
            "space.bilibili.com" => space(&segments, &query),
            "live.bilibili.com" => live(&segments),
            "t.bilibili.com" => match segments.first() {
                Some(id) if id.bytes().all(|byte| byte.is_ascii_digit()) => {
                    Some(Address::Dynamic((*id).to_owned()))
                }
                _ => Some(Address::Dynamics),
            },
            "message.bilibili.com" => Some(message(url.fragment().unwrap_or_default())),
            host if SHORT_HOSTS.contains(&host) => segments
                .first()
                .map(|code| Address::Short((*code).to_owned())),
            _ => None,
        }
    }

    #[must_use]
    pub fn url(&self) -> String {
        match self {
            Address::Home => "https://www.bilibili.com/".to_owned(),
            Address::Popular => "https://www.bilibili.com/v/popular/all".to_owned(),
            Address::Ranking => "https://www.bilibili.com/v/popular/rank/all".to_owned(),
            Address::Live => "https://live.bilibili.com/".to_owned(),
            Address::Dynamics => "https://t.bilibili.com/".to_owned(),
            Address::Video { bvid, part, at } => {
                let mut url = format!("https://www.bilibili.com/video/{bvid}/");
                let mut query = Vec::new();
                if let Some(part) = part.filter(|part| *part > 1) {
                    query.push(format!("p={part}"));
                }
                if let Some(at) = at.filter(|at| !at.is_zero()) {
                    query.push(format!("t={}", at.as_secs()));
                }
                if !query.is_empty() {
                    url.push('?');
                    url.push_str(&query.join("&"));
                }
                url
            }
            Address::User(mid) => format!("https://space.bilibili.com/{mid}"),
            Address::Room(room) => format!("https://live.bilibili.com/{room}"),
            Address::Dynamic(id) => format!("https://t.bilibili.com/{id}"),
            Address::Search(query) => format!(
                "https://search.bilibili.com/all?keyword={}",
                encode_component(query)
            ),
            Address::WatchLater => "https://www.bilibili.com/watchlater/list".to_owned(),
            Address::History => "https://www.bilibili.com/history".to_owned(),
            Address::Favorites(Some(folder)) => {
                format!("https://www.bilibili.com/medialist/detail/ml{folder}")
            }
            Address::Favorites(None) => "https://space.bilibili.com/favlist".to_owned(),
            Address::Messages => "https://message.bilibili.com/#/whisper".to_owned(),
            Address::Chat(mid) => format!("https://message.bilibili.com/#/whisper/mid{mid}"),
            Address::Notifications => "https://message.bilibili.com/#/reply".to_owned(),
            Address::Short(code) => format!("https://b23.tv/{code}"),
        }
    }
}

fn video_id(text: &str) -> Option<Bvid> {
    if let Some(bvid) = Bvid::parse(text) {
        return Some(bvid);
    }
    let digits = text
        .strip_prefix("av")
        .or_else(|| text.strip_prefix("AV"))?;
    digits
        .parse()
        .ok()
        .filter(|aid| *aid > 0)
        .map(|aid| Bvid::from_aid(Aid::new(aid)))
}

fn moment(text: &str) -> Option<Duration> {
    let seconds: f64 = text.trim_end_matches('s').parse().ok()?;
    (seconds.is_finite() && seconds > 0.0).then(|| saturating_seconds(seconds))
}

fn main_site(segments: &[&str], query: &dyn Fn(&str) -> Option<String>) -> Option<Address> {
    match segments {
        [] => Some(Address::Home),
        ["video", id, ..] => video_id(id).map(|bvid| Address::Video {
            bvid,
            part: query("p").and_then(|part| part.parse().ok()),
            at: query("t").and_then(|at| moment(&at)),
        }),
        ["v", "popular", "rank", ..] => Some(Address::Ranking),
        ["v", "popular", ..] => Some(Address::Popular),
        ["watchlater", ..] => Some(Address::WatchLater),
        ["list", "watchlater", ..] => Some(
            query("bvid")
                .and_then(|id| video_id(&id))
                .map_or(Address::WatchLater, Address::video),
        ),
        ["history"] | ["account", "history"] => Some(Address::History),
        ["opus", id, ..] => Some(Address::Dynamic((*id).to_owned())),
        ["medialist", "detail", list] => list
            .strip_prefix("ml")
            .and_then(|folder| folder.parse().ok())
            .map(|folder| Address::Favorites(Some(FolderId::new(folder)))),
        ["search"] => query("keyword").map(Address::Search),
        _ => None,
    }
}

fn space(segments: &[&str], query: &dyn Fn(&str) -> Option<String>) -> Option<Address> {
    match segments {
        ["favlist"] => Some(Address::Favorites(None)),
        [mid, "favlist", ..] if mid.parse::<u64>().is_ok() => Some(Address::Favorites(
            query("fid")
                .and_then(|folder| folder.parse().ok())
                .map(FolderId::new),
        )),
        [mid, ..] => mid.parse().ok().map(|mid| Address::User(Mid::new(mid))),
        [] => None,
    }
}

fn live(segments: &[&str]) -> Option<Address> {
    let room = match segments {
        [] => return Some(Address::Live),
        ["h5", room, ..] | ["blanc", room, ..] | [room, ..] => room,
    };
    room.parse()
        .ok()
        .map(|room| Address::Room(RoomId::new(room)))
        .or(Some(Address::Live))
}

fn message(fragment: &str) -> Address {
    let parts: Vec<&str> = fragment
        .trim_start_matches('/')
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    match parts.as_slice() {
        ["whisper", talker, ..] => talker
            .strip_prefix("mid")
            .and_then(|mid| mid.parse().ok())
            .map_or(Address::Messages, |mid| Address::Chat(Mid::new(mid))),
        ["reply" | "at" | "love" | "system", ..] => Address::Notifications,
        _ => Address::Messages,
    }
}

fn app_link(url: &Url) -> Option<Address> {
    let host = url.host_str()?;
    let first = url
        .path_segments()
        .and_then(|mut segments| segments.find(|segment| !segment.is_empty()))?;
    match host {
        "video" => video_id(first)
            .or_else(|| first.parse().ok().map(|aid| Bvid::from_aid(Aid::new(aid))))
            .map(Address::video),
        "space" => first.parse().ok().map(|mid| Address::User(Mid::new(mid))),
        "live" => first
            .parse()
            .ok()
            .map(|room| Address::Room(RoomId::new(room))),
        "following" | "opus" => Some(Address::Dynamic(first.to_owned())),
        _ => None,
    }
}
