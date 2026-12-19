use std::time::Duration;

use serde_json::Value;
use social_kit::{Mark, Rich};

use crate::comment::Image;
use crate::ids::{Aid, Bvid, Mid, RoomId, Thread};
use crate::json::{Fields, clock, optional, picture};
use crate::video::{Owner, Stat, Video};

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Body {
    None,
    Video(Video),
    Pictures(Vec<Image>),
    Article {
        title: String,
        summary: String,
        cover: Option<String>,
        url: String,
    },
    Live {
        room: RoomId,
        title: String,
        cover: String,
        live: bool,
        audience: String,
    },
    Unavailable(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DynamicStat {
    pub comments: u64,
    pub forwards: u64,
    pub likes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Dynamic {
    pub id: String,
    pub author: Owner,
    pub action: String,
    pub published: Option<i64>,
    pub title: Option<String>,
    pub text: Rich,
    pub body: Body,
    pub forwarded: Option<Box<Dynamic>>,
    pub stat: DynamicStat,
    pub liked: bool,
    pub thread: Option<Thread>,
    pub topic: Option<String>,
    pub pinned: bool,
}

impl Dynamic {
    pub fn from_json(value: &Value) -> Option<Dynamic> {
        let modules = value.at("modules");
        let author = modules.at("module_author");
        let content = modules.at("module_dynamic");
        let major = content.at("major");
        let stat = modules.at("module_stat");
        let basic = value.at("basic");
        let id = value.text("id_str");
        let opus = major.at("opus");
        let text = match content.at("desc") {
            Value::Object(_) => rich_nodes(content.at("desc")),
            _ => rich_nodes(opus.at("summary")),
        };
        let thread_oid = basic.number("comment_id_str");
        let forwarded = value
            .get("orig")
            .filter(|orig| orig.is_object())
            .and_then(Dynamic::from_json)
            .map(Box::new);
        if id.is_empty() && forwarded.is_none() && author.is_null() {
            return None;
        }
        Some(Dynamic {
            id,
            author: Owner {
                mid: Mid::new(author.number("mid")),
                name: author.text("name"),
                face: picture(&author.text("face")),
            },
            action: author.text("pub_action"),
            published: crate::video::timestamp(author.signed("pub_ts")),
            title: optional(opus.text("title")),
            text,
            body: body(value.text("type").as_str(), major),
            forwarded,
            stat: DynamicStat {
                comments: stat
                    .path(&["comment", "count"])
                    .as_u64()
                    .unwrap_or_default(),
                forwards: stat
                    .path(&["forward", "count"])
                    .as_u64()
                    .unwrap_or_default(),
                likes: stat.path(&["like", "count"]).as_u64().unwrap_or_default(),
            },
            liked: stat.path(&["like", "status"]).as_bool().unwrap_or_default(),
            thread: (thread_oid > 0).then(|| Thread {
                kind: basic.number("comment_type") as u32,
                oid: thread_oid,
            }),
            topic: optional(
                content
                    .path(&["topic", "name"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
            pinned: modules.path(&["module_tag", "text"]).as_str().is_some(),
        })
    }

    pub fn page(value: &Value) -> (Vec<Dynamic>, Option<String>) {
        let items = value
            .items("items")
            .iter()
            .filter_map(Dynamic::from_json)
            .collect();
        let next = value
            .flag("has_more")
            .then(|| value.text("offset"))
            .and_then(optional);
        (items, next)
    }

    pub fn detail(value: &Value) -> crate::Result<Dynamic> {
        Dynamic::from_json(value.at("item"))
            .ok_or_else(|| crate::Error::Missing("dynamic".to_owned()))
    }
}

fn body(kind: &str, major: &Value) -> Body {
    match major.text("type").as_str() {
        "MAJOR_TYPE_ARCHIVE" | "MAJOR_TYPE_UGC_SEASON" => {
            let archive = match major.get("archive") {
                Some(archive) => archive,
                None => major.at("ugc_season"),
            };
            archive_video(archive).map_or(Body::None, Body::Video)
        }
        "MAJOR_TYPE_DRAW" => Body::Pictures(
            major
                .path(&["draw", "items"])
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|item| image(item, "src"))
                .collect(),
        ),
        "MAJOR_TYPE_OPUS" => {
            let pictures: Vec<Image> = major
                .path(&["opus", "pics"])
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_default()
                .iter()
                .map(|item| image(item, "url"))
                .collect();
            match (pictures.is_empty(), kind) {
                (false, _) => Body::Pictures(pictures),
                (true, "DYNAMIC_TYPE_ARTICLE") => Body::Article {
                    title: major
                        .path(&["opus", "title"])
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    summary: major
                        .path(&["opus", "summary", "text"])
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                    cover: None,
                    url: picture(
                        major
                            .path(&["opus", "jump_url"])
                            .as_str()
                            .unwrap_or_default(),
                    ),
                },
                (true, _) => Body::None,
            }
        }
        "MAJOR_TYPE_ARTICLE" => {
            let article = major.at("article");
            Body::Article {
                title: article.text("title"),
                summary: article.text("desc"),
                cover: article
                    .items("covers")
                    .first()
                    .map(|cover| picture(&crate::json::text(cover))),
                url: picture(&article.text("jump_url")),
            }
        }
        "MAJOR_TYPE_LIVE_RCMD" => {
            let content: Value = serde_json::from_str(
                major
                    .path(&["live_rcmd", "content"])
                    .as_str()
                    .unwrap_or_default(),
            )
            .unwrap_or(Value::Null);
            let info = content.at("live_play_info");
            Body::Live {
                room: RoomId::new(info.number("room_id")),
                title: info.text("title"),
                cover: picture(&info.text("cover")),
                live: info.number("live_status") == 1,
                audience: info
                    .path(&["watched_show", "text_large"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            }
        }
        "MAJOR_TYPE_LIVE" => {
            let live = major.at("live");
            Body::Live {
                room: RoomId::new(live.number("id")),
                title: live.text("title"),
                cover: picture(&live.text("cover")),
                live: live.number("live_state") == 1,
                audience: live.text("desc_first"),
            }
        }
        "MAJOR_TYPE_NONE" => Body::Unavailable(
            major
                .path(&["none", "tips"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        ),
        "" => Body::None,
        other => Body::Unavailable(other.to_owned()),
    }
}

fn image(value: &Value, key: &str) -> Image {
    Image {
        url: picture(&value.text(key)),
        width: value.number("width") as u32,
        height: value.number("height") as u32,
    }
}

fn archive_video(archive: &Value) -> Option<Video> {
    let bvid = Bvid::parse(&archive.text("bvid")).or_else(|| {
        let aid = archive.number("aid");
        (aid > 0).then(|| Bvid::from_aid(Aid::new(aid)))
    })?;
    let mut video = Video::bare(bvid);
    video.title = archive.text("title");
    video.cover = picture(&archive.text("cover"));
    video.duration = clock(&archive.text("duration_text"));
    if video.duration == Duration::ZERO {
        video.duration = archive.seconds("duration");
    }
    let stat = archive.at("stat");
    video.stat = Stat {
        views: crate::json::number(stat.at("play")),
        danmaku: crate::json::number(stat.at("danmaku")),
        ..Stat::default()
    };
    Some(video)
}

pub(crate) fn rich_nodes(desc: &Value) -> Rich {
    let nodes = desc.items("rich_text_nodes");
    if nodes.is_empty() {
        return Rich::linked(&desc.text("text"));
    }
    let mut rich = Rich::default();
    for node in nodes {
        let text = node.text("text");
        let link = match node.text("type").as_str() {
            "RICH_TEXT_NODE_TYPE_AT" => {
                Some(format!("https://space.bilibili.com/{}", node.text("rid")))
            }
            "RICH_TEXT_NODE_TYPE_TOPIC"
            | "RICH_TEXT_NODE_TYPE_WEB"
            | "RICH_TEXT_NODE_TYPE_BV"
            | "RICH_TEXT_NODE_TYPE_AV"
            | "RICH_TEXT_NODE_TYPE_OGV_SEASON"
            | "RICH_TEXT_NODE_TYPE_LOTTERY"
            | "RICH_TEXT_NODE_TYPE_VOTE" => optional(picture(&node.text("jump_url"))),
            _ => None,
        };
        match link {
            Some(url) => rich.push_marked(&text, Mark::Link(url)),
            None => crate::rich::push_linked(&mut rich, &text),
        }
    }
    rich
}
