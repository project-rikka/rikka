use serde_json::Value;
use social_kit::Rich;

use crate::ids::{Mid, Rpid, Thread};
use crate::json::{Fields, optional, picture};
use crate::rich::mark_all;
use crate::video::Owner;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Emote {
    pub text: String,
    pub url: String,
    pub large: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Image {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Content {
    pub rich: Rich,
    pub emotes: Vec<Emote>,
    pub pictures: Vec<Image>,
}

impl Content {
    pub(crate) fn from_json(value: &Value) -> Content {
        let message = value.text("message");
        let mut rich = Rich::linked(&message);
        if let Some(mentions) = value.at("at_name_to_mid").as_object() {
            for (name, mid) in mentions {
                mark_all(
                    &mut rich,
                    &format!("@{name}"),
                    &format!("https://space.bilibili.com/{}", crate::json::number(mid)),
                );
            }
        }
        if let Some(jumps) = value.at("jump_url").as_object() {
            for (keyword, jump) in jumps {
                let target = match jump.text("pc_url") {
                    url if url.starts_with("http") => url,
                    _ => crate::address::Address::Search(keyword.clone()).url(),
                };
                mark_all(&mut rich, keyword, &target);
            }
        }
        let emotes = value
            .at("emote")
            .as_object()
            .map(|emotes| {
                emotes
                    .iter()
                    .map(|(text, emote)| Emote {
                        text: text.clone(),
                        url: picture(&emote.text("url")),
                        large: emote.path(&["meta", "size"]).as_u64() == Some(2),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let pictures = value
            .items("pictures")
            .iter()
            .map(|image| Image {
                url: picture(&image.text("img_src")),
                width: image.number("img_width") as u32,
                height: image.number("img_height") as u32,
            })
            .filter(|image| !image.url.is_empty())
            .collect();
        Content {
            rich,
            emotes,
            pictures,
        }
    }

    #[must_use]
    pub fn only_emote(&self) -> Option<&Emote> {
        let text = self.rich.text().trim();
        self.emotes.iter().find(|emote| emote.text == text)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Member {
    pub owner: Owner,
    pub level: u8,
    pub premium: bool,
}

impl Member {
    fn from_json(value: &Value) -> Member {
        Member {
            owner: Owner {
                mid: Mid::new(value.number("mid")),
                name: value.text("uname"),
                face: picture(&value.text("avatar")),
            },
            level: value
                .path(&["level_info", "current_level"])
                .as_u64()
                .unwrap_or_default() as u8,
            premium: value
                .path(&["vip", "vipStatus"])
                .as_u64()
                .unwrap_or_default()
                == 1,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    pub rpid: Rpid,
    pub thread: Thread,
    pub root: Option<Rpid>,
    pub parent: Option<Rpid>,
    pub member: Member,
    pub content: Content,
    pub likes: u64,
    pub liked: bool,
    pub sent: i64,
    pub reply_count: u64,
    pub replies: Vec<Comment>,
    pub up_liked: bool,
    pub up_replied: bool,
    pub pinned: bool,
    pub location: Option<String>,
}

impl Comment {
    pub fn from_json(value: &Value) -> Option<Comment> {
        let rpid = value.number("rpid");
        if rpid == 0 {
            return None;
        }
        let nonzero = |key: &str| Some(value.number(key)).filter(|id| *id > 0).map(Rpid::new);
        Some(Comment {
            rpid: Rpid::new(rpid),
            thread: Thread {
                kind: value.number("type") as u32,
                oid: value.number("oid"),
            },
            root: nonzero("root"),
            parent: nonzero("parent"),
            member: Member::from_json(value.at("member")),
            content: Content::from_json(value.at("content")),
            likes: value.number("like"),
            liked: value.signed("action") == 1,
            sent: value.signed("ctime"),
            reply_count: value.number("rcount").max(value.number("count")),
            replies: value
                .items("replies")
                .iter()
                .filter_map(Comment::from_json)
                .collect(),
            up_liked: value
                .path(&["up_action", "like"])
                .as_bool()
                .unwrap_or_default(),
            up_replied: value
                .path(&["up_action", "reply"])
                .as_bool()
                .unwrap_or_default(),
            pinned: false,
            location: optional(
                value
                    .path(&["reply_control", "location"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CommentSort {
    #[default]
    Hot,
    Time,
}

impl CommentSort {
    #[must_use]
    pub fn mode(self) -> u32 {
        match self {
            CommentSort::Hot => 3,
            CommentSort::Time => 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct CommentPage {
    pub comments: Vec<Comment>,
    pub next: Option<String>,
    pub count: u64,
    pub closed: bool,
}

impl CommentPage {
    pub fn from_json(value: &Value, first: bool) -> CommentPage {
        let mut comments = Vec::new();
        if first {
            let pinned = value
                .items("top_replies")
                .iter()
                .chain(
                    value
                        .path(&["upper", "top"])
                        .as_object()
                        .map(|_| value.path(&["upper", "top"])),
                )
                .filter_map(Comment::from_json);
            for mut comment in pinned {
                if comments
                    .iter()
                    .any(|known: &Comment| known.rpid == comment.rpid)
                {
                    continue;
                }
                comment.pinned = true;
                comments.push(comment);
            }
        }
        let pinned: Vec<Rpid> = comments.iter().map(|comment| comment.rpid).collect();
        comments.extend(
            value
                .items("replies")
                .iter()
                .filter_map(Comment::from_json)
                .filter(|comment| !pinned.contains(&comment.rpid)),
        );
        let cursor = value.at("cursor");
        let next = optional(
            cursor
                .path(&["pagination_reply", "next_offset"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        );
        CommentPage {
            comments,
            next: next.filter(|_| !cursor.flag("is_end")),
            count: cursor.number("all_count"),
            closed: false,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct ReplyPage {
    pub root: Option<Comment>,
    pub replies: Vec<Comment>,
    pub page: u32,
    pub count: u64,
    pub more: bool,
}

impl ReplyPage {
    pub fn from_json(value: &Value, page: u32) -> ReplyPage {
        let cursor = value.at("page");
        let size = cursor.number("size").max(1);
        let count = cursor.number("count");
        ReplyPage {
            root: Comment::from_json(value.at("root")),
            replies: value
                .items("replies")
                .iter()
                .filter_map(Comment::from_json)
                .collect(),
            page,
            count,
            more: u64::from(page) * size < count,
        }
    }
}
