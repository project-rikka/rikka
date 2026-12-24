use std::time::Duration;

use rikka_types::saturating_seconds;
use serde_json::Value;
use social_kit::Rich;

use crate::ids::{Aid, Bvid, Cid, Mid};
use crate::json::{Fields, clock, optional, picture, plain};

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Owner {
    pub mid: Mid,
    pub name: String,
    pub face: String,
}

impl Owner {
    pub(crate) fn from_json(value: &Value) -> Owner {
        Owner {
            mid: Mid::new(value.number("mid")),
            name: match value.text("name") {
                name if name.is_empty() => value.text("uname"),
                name => name,
            },
            face: picture(&match value.text("face") {
                face if face.is_empty() => value.text("avatar"),
                face => face,
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stat {
    pub views: u64,
    pub danmaku: u64,
    pub replies: u64,
    pub likes: u64,
    pub coins: u64,
    pub favorites: u64,
    pub shares: u64,
}

impl Stat {
    pub(crate) fn from_json(value: &Value) -> Stat {
        let either = |a: &str, b: &str| value.number(a).max(value.number(b));
        Stat {
            views: either("view", "play"),
            danmaku: either("danmaku", "dm"),
            replies: value.number("reply"),
            likes: value.number("like"),
            coins: value.number("coin"),
            favorites: either("favorite", "collect"),
            shares: value.number("share"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Video {
    pub bvid: Bvid,
    pub aid: Aid,
    pub cid: Option<Cid>,
    pub title: String,
    pub cover: String,
    pub duration: Duration,
    pub owner: Owner,
    pub stat: Stat,
    pub published: Option<i64>,
    pub reason: Option<String>,
    pub progress: Option<Duration>,
    pub watched_at: Option<i64>,
}

impl Video {
    #[must_use]
    pub fn bare(bvid: Bvid) -> Video {
        Video {
            aid: bvid.to_aid(),
            bvid,
            cid: None,
            title: String::new(),
            cover: String::new(),
            duration: Duration::ZERO,
            owner: Owner::default(),
            stat: Stat::default(),
            published: None,
            reason: None,
            progress: None,
            watched_at: None,
        }
    }

    fn identified(value: &Value, aid_key: &str) -> Option<Video> {
        let bvid = Bvid::parse(&value.text("bvid")).or_else(|| {
            let aid = value.number(aid_key);
            (aid > 0).then(|| Bvid::from_aid(Aid::new(aid)))
        })?;
        Some(Video::bare(bvid))
    }

    pub(crate) fn from_archive(value: &Value) -> Option<Video> {
        let aid_key = if value.number("aid") > 0 { "aid" } else { "id" };
        let mut video = Video::identified(value, aid_key)?;
        video.cid = cid(value.number("cid"));
        video.title = plain(&value.text("title"));
        video.cover = picture(&value.text("pic"));
        video.duration = value.seconds("duration");
        video.owner = Owner::from_json(value.at("owner"));
        video.stat = Stat::from_json(value.at("stat"));
        video.published = timestamp(value.signed("pubdate"));
        video.reason = optional(
            value
                .path(&["rcmd_reason", "content"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        );
        video.progress = progress(value.signed("progress"));
        Some(video)
    }

    pub(crate) fn from_search(value: &Value) -> Option<Video> {
        let mut video = Video::identified(value, "aid")?;
        video.title = plain(&value.text("title"));
        video.cover = picture(&value.text("pic"));
        video.duration = clock(&value.text("duration"));
        video.owner = Owner {
            mid: Mid::new(value.number("mid")),
            name: value.text("author"),
            face: picture(&value.text("upic")),
        };
        video.stat = Stat {
            views: value.number("play"),
            danmaku: value.number("video_review").max(value.number("danmaku")),
            likes: value.number("like"),
            favorites: value.number("favorites"),
            replies: value.number("review"),
            ..Stat::default()
        };
        video.published = timestamp(value.signed("pubdate"));
        Some(video)
    }

    pub(crate) fn from_space(value: &Value) -> Option<Video> {
        let mut video = Video::identified(value, "param")?;
        video.cid = cid(value.number("first_cid"));
        video.title = value.text("title");
        video.cover = picture(&value.text("cover"));
        video.duration = value.seconds("duration");
        video.owner.name = value.text("author");
        video.stat = Stat {
            views: value.number("play"),
            danmaku: value.number("danmaku"),
            ..Stat::default()
        };
        video.published = timestamp(value.signed("ctime"));
        video.progress = progress(
            value
                .path(&["history", "progress"])
                .as_i64()
                .unwrap_or_default(),
        );
        Some(video)
    }

    pub(crate) fn from_history(value: &Value) -> Option<Video> {
        let history = value.at("history");
        if history.text("business") != "archive" {
            return None;
        }
        let mut video = Video::identified(history, "oid")?;
        video.cid = cid(history.number("cid"));
        video.title = value.text("title");
        video.cover = picture(&value.text("cover"));
        video.duration = value.seconds("duration");
        video.owner = Owner {
            mid: Mid::new(value.number("author_mid")),
            name: value.text("author_name"),
            face: picture(&value.text("author_face")),
        };
        video.progress = match value.signed("progress") {
            -1 => Some(video.duration),
            seconds => progress(seconds),
        };
        video.watched_at = timestamp(value.signed("view_at"));
        Some(video)
    }

    pub(crate) fn from_favorite(value: &Value) -> Option<Video> {
        let mut video = Video::identified(value, "id")?;
        video.cid = cid(value
            .path(&["ugc", "first_cid"])
            .as_u64()
            .unwrap_or_default());
        video.title = value.text("title");
        video.cover = picture(&value.text("cover"));
        video.duration = value.seconds("duration");
        video.owner = Owner::from_json(value.at("upper"));
        video.stat = Stat::from_json(value.at("cnt_info"));
        video.published = timestamp(value.signed("pubtime"));
        Some(video)
    }

    #[must_use]
    pub fn is_watched(&self) -> bool {
        self.progress.is_some_and(|progress| {
            !self.duration.is_zero() && progress + Duration::from_secs(5) >= self.duration
        })
    }
}

fn cid(value: u64) -> Option<Cid> {
    (value > 0).then(|| Cid::new(value))
}

pub(crate) fn timestamp(seconds: i64) -> Option<i64> {
    (seconds > 0).then_some(seconds)
}

fn progress(seconds: i64) -> Option<Duration> {
    (seconds > 0).then(|| Duration::from_secs(seconds as u64))
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Part {
    pub cid: Cid,
    pub page: u32,
    pub title: String,
    pub duration: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Collection {
    pub id: u64,
    pub title: String,
    pub videos: Vec<Video>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rights {
    pub downloadable: bool,
    pub charged: bool,
    pub interactive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct VideoDetail {
    pub video: Video,
    pub description: Rich,
    pub parts: Vec<Part>,
    pub tags: Vec<String>,
    pub staff: Vec<Owner>,
    pub collection: Option<Collection>,
    pub related: Vec<Video>,
    pub fans: u64,
    pub following: bool,
    pub rights: Rights,
}

impl VideoDetail {
    pub fn from_json(value: &Value) -> crate::Result<VideoDetail> {
        let view = match value.get("View") {
            Some(view) => view,
            None => value,
        };
        let video = Video::from_archive(view)
            .ok_or_else(|| crate::Error::Unreadable("the video carries no id".to_owned()))?;
        let parts = view
            .items("pages")
            .iter()
            .map(|page| Part {
                cid: Cid::new(page.number("cid")),
                page: page.number("page") as u32,
                title: page.text("part"),
                duration: page.seconds("duration"),
            })
            .collect();
        let collection = view
            .get("ugc_season")
            .filter(|season| season.is_object())
            .map(|season| Collection {
                id: season.number("id"),
                title: season.text("title"),
                videos: season
                    .items("sections")
                    .iter()
                    .flat_map(|section| section.items("episodes"))
                    .filter_map(|episode| {
                        let mut video = Video::from_archive(episode.at("arc"))
                            .or_else(|| Video::from_archive(episode))?;
                        if let Some(bvid) = Bvid::parse(&episode.text("bvid")) {
                            video.aid = bvid.to_aid();
                            video.bvid = bvid;
                        }
                        video.cid = cid(episode.number("cid")).or(video.cid);
                        if video.title.is_empty() {
                            video.title = episode.text("title");
                        }
                        Some(video)
                    })
                    .collect(),
            });
        let rights = view.at("rights");
        Ok(VideoDetail {
            description: description(view),
            parts,
            tags: value
                .items("Tags")
                .iter()
                .map(|tag| tag.text("tag_name"))
                .filter(|tag| !tag.is_empty())
                .collect(),
            staff: view.items("staff").iter().map(Owner::from_json).collect(),
            collection,
            related: value
                .items("Related")
                .iter()
                .filter_map(Video::from_archive)
                .collect(),
            fans: value
                .path(&["Card", "card", "fans"])
                .as_u64()
                .unwrap_or_default(),
            following: value
                .path(&["Card", "following"])
                .as_bool()
                .unwrap_or_default(),
            rights: Rights {
                downloadable: rights.flag("download"),
                charged: view.flag("is_upower_exclusive"),
                interactive: rights.flag("is_stein_gate"),
            },
            video,
        })
    }
}

fn description(view: &Value) -> Rich {
    let nodes = view.items("desc_v2");
    if nodes.is_empty() {
        return Rich::linked(&view.text("desc"));
    }
    let mut rich = Rich::default();
    for node in nodes {
        let text = node.text("raw_text");
        match node.number("type") {
            2 => rich.push_marked(
                &format!("@{text}"),
                social_kit::Mark::Link(format!(
                    "https://space.bilibili.com/{}",
                    node.number("biz_id")
                )),
            ),
            _ => crate::rich::push_linked(&mut rich, &text),
        }
    }
    rich
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Relation {
    pub liked: bool,
    pub disliked: bool,
    pub coins: u32,
    pub favorited: bool,
    pub following: bool,
}

impl Relation {
    pub fn from_json(value: &Value) -> Relation {
        Relation {
            liked: value.flag("like"),
            disliked: value.flag("dislike"),
            coins: value.number("coin") as u32,
            favorited: value.flag("favorite"),
            following: value.flag("attention"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SubtitleTrack {
    pub language: String,
    pub name: String,
    pub url: String,
    pub automatic: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chapter {
    pub title: String,
    pub start: Duration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct PlayerInfo {
    pub subtitles: Vec<SubtitleTrack>,
    pub chapters: Vec<Chapter>,
    pub resume: Option<(Cid, Duration)>,
    pub online: Option<String>,
}

impl PlayerInfo {
    pub fn from_json(value: &Value) -> PlayerInfo {
        let subtitles = value
            .path(&["subtitle", "subtitles"])
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter_map(|track| {
                let url = picture(&track.text("subtitle_url"));
                let language = track.text("lan");
                (!url.is_empty()).then(|| SubtitleTrack {
                    automatic: language.starts_with("ai-") || track.number("ai_type") > 0,
                    name: track.text("lan_doc"),
                    language,
                    url,
                })
            })
            .collect();
        let chapters = value
            .items("view_points")
            .iter()
            .map(|point| Chapter {
                title: point.text("content"),
                start: point.seconds("from"),
            })
            .collect();
        let resume_ms = value.signed("last_play_time");
        let resume_cid = value.number("last_play_cid");
        PlayerInfo {
            subtitles,
            chapters,
            resume: (resume_ms > 0 && resume_cid > 0).then(|| {
                (
                    Cid::new(resume_cid),
                    Duration::from_millis(resume_ms as u64),
                )
            }),
            online: optional(
                value
                    .path(&["online_count"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cue {
    pub from: Duration,
    pub to: Duration,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subtitle {
    pub cues: Vec<Cue>,
}

impl Subtitle {
    pub fn from_json(value: &Value) -> Subtitle {
        let mut cues: Vec<Cue> = value
            .items("body")
            .iter()
            .map(|cue| Cue {
                from: saturating_seconds(cue.decimal("from")),
                to: saturating_seconds(cue.decimal("to")),
                text: cue.text("content"),
            })
            .filter(|cue| cue.to > cue.from && !cue.text.is_empty())
            .collect();
        cues.sort_by_key(|cue| cue.from);
        Subtitle { cues }
    }

    #[must_use]
    pub fn at(&self, moment: Duration) -> Option<&str> {
        let after = self.cues.partition_point(|cue| cue.from <= moment);
        self.cues[..after]
            .iter()
            .rev()
            .take(4)
            .find(|cue| cue.to > moment)
            .map(|cue| cue.text.as_str())
    }
}
