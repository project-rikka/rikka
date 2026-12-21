use serde_json::Value;

use crate::ids::Mid;
use crate::json::{Fields, optional, picture};
use crate::video::Owner;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Said {
    Text(String),
    Picture {
        url: String,
        width: u32,
        height: u32,
    },
    Withdrawn,
    Card {
        title: String,
        summary: String,
        cover: Option<String>,
        url: Option<String>,
    },
    Tip(String),
    Unsupported(u32),
}

impl Said {
    fn from_wire(kind: u32, content: &str, status: u64) -> Said {
        if status == 1 {
            return Said::Withdrawn;
        }
        let body: Value = serde_json::from_str(content).unwrap_or(Value::Null);
        let link = |value: &Value| {
            [
                value.text("url"),
                value.text("jump_uri"),
                value.text("jump_url"),
                value.text("uri"),
            ]
            .into_iter()
            .find(|url| url.starts_with("http"))
            .or_else(|| {
                crate::ids::Bvid::parse(&value.text("bvid"))
                    .map(|bvid| crate::address::Address::video(bvid).url())
            })
        };
        match kind {
            1 => Said::Text(body.text("content")),
            2 | 6 => Said::Picture {
                url: picture(&body.text("url")),
                width: body.number("width") as u32,
                height: body.number("height") as u32,
            },
            5 => Said::Withdrawn,
            7 | 11 | 12 | 13 | 14 => Said::Card {
                title: match body.text("title") {
                    title if title.is_empty() => body.text("headline"),
                    title => title,
                },
                summary: [body.text("desc"), body.text("author")]
                    .into_iter()
                    .find(|text| !text.is_empty())
                    .unwrap_or_default(),
                cover: optional(picture(&match body.text("thumb") {
                    thumb if thumb.is_empty() => body.text("cover"),
                    thumb => thumb,
                })),
                url: link(&body),
            },
            10 => Said::Card {
                title: body.text("title"),
                summary: body.text("text"),
                cover: None,
                url: link(&body),
            },
            18 => Said::Tip(body.text("content")),
            kind => match body.text("content") {
                text if !text.is_empty() => Said::Text(text),
                _ => Said::Unsupported(kind),
            },
        }
    }

    #[must_use]
    pub fn preview(&self) -> String {
        match self {
            Said::Text(text) | Said::Tip(text) => text.clone(),
            Said::Card { title, .. } => title.clone(),
            Said::Picture { .. } | Said::Withdrawn | Said::Unsupported(_) => String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChatMessage {
    pub seqno: u64,
    pub key: u64,
    pub sender: Mid,
    pub said: Said,
    pub sent: i64,
}

impl ChatMessage {
    fn from_json(value: &Value) -> ChatMessage {
        ChatMessage {
            seqno: value.number("msg_seqno"),
            key: value.number("msg_key"),
            sender: Mid::new(value.number("sender_uid")),
            said: Said::from_wire(
                value.number("msg_type") as u32,
                &value.text("content"),
                value.number("msg_status"),
            ),
            sent: value.signed("timestamp"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChatPage {
    pub messages: Vec<ChatMessage>,
    pub older: Option<u64>,
}

impl ChatPage {
    pub fn from_json(value: &Value) -> ChatPage {
        let mut messages: Vec<ChatMessage> = value
            .items("messages")
            .iter()
            .map(ChatMessage::from_json)
            .collect();
        messages.sort_by_key(|message| message.seqno);
        let oldest = messages.first().map(|message| message.seqno);
        ChatPage {
            messages,
            older: oldest.filter(|_| value.flag("has_more")),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Conversation {
    pub talker: Mid,
    pub kind: u32,
    pub name: Option<String>,
    pub face: Option<String>,
    pub unread: u32,
    pub last: Option<ChatMessage>,
    pub at: i64,
    pub muted: bool,
    pub pinned: bool,
    pub system: bool,
    pub max_seqno: u64,
}

impl Conversation {
    fn from_json(value: &Value) -> Conversation {
        let account = value.at("account_info");
        let group = value.text("group_name");
        Conversation {
            talker: Mid::new(value.number("talker_id")),
            kind: value.number("session_type") as u32,
            name: optional(account.text("name")).or_else(|| optional(group)),
            face: optional(picture(&account.text("pic_url")))
                .or_else(|| optional(picture(&value.text("group_cover")))),
            unread: value.number("unread_count") as u32,
            last: value
                .get("last_msg")
                .filter(|last| last.is_object())
                .map(ChatMessage::from_json),
            at: value.signed("session_ts") / 1000,
            muted: value.flag("is_dnd"),
            pinned: value.signed("top_ts") > 0,
            system: value.number("system_msg_type") > 0,
            max_seqno: value.number("max_seqno"),
        }
    }

    pub fn list(value: &Value) -> (Vec<Conversation>, bool) {
        (
            value
                .items("session_list")
                .iter()
                .map(Conversation::from_json)
                .collect(),
            value.flag("has_more"),
        )
    }

    #[must_use]
    pub fn is_user(&self) -> bool {
        self.kind == 1 && !self.system
    }
}

pub fn user_cards(value: &Value) -> Vec<Owner> {
    value
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(Owner::from_json)
        .filter(|owner| owner.mid.get() > 0)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeKind {
    Reply,
    Mention,
    Like,
}

impl NoticeKind {
    pub const ALL: [NoticeKind; 3] = [NoticeKind::Reply, NoticeKind::Mention, NoticeKind::Like];
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Notice {
    pub id: u64,
    pub kind: NoticeKind,
    pub user: Owner,
    pub others: u64,
    pub title: String,
    pub said: String,
    pub picture: Option<String>,
    pub url: Option<String>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct NoticePage {
    pub notices: Vec<Notice>,
    pub next: Option<(u64, i64)>,
}

impl NoticePage {
    pub fn from_json(kind: NoticeKind, value: &Value) -> NoticePage {
        let (items, cursor) = match kind {
            NoticeKind::Like => (
                value.path(&["total", "items"]),
                value.path(&["total", "cursor"]),
            ),
            NoticeKind::Reply | NoticeKind::Mention => (value.at("items"), value.at("cursor")),
        };
        let time_key = match kind {
            NoticeKind::Reply => "reply_time",
            NoticeKind::Mention => "at_time",
            NoticeKind::Like => "like_time",
        };
        let notices = items
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .map(|entry| {
                let item = entry.at("item");
                let users = entry.items("users");
                let user = match users.first() {
                    Some(first) => first,
                    None => entry.at("user"),
                };
                let url = [item.text("uri"), item.text("native_uri")]
                    .into_iter()
                    .find(|url| url.starts_with("http"));
                Notice {
                    id: entry.number("id"),
                    kind,
                    user: Owner {
                        mid: Mid::new(user.number("mid")),
                        name: user.text("nickname"),
                        face: picture(&user.text("avatar")),
                    },
                    others: entry.number("counts").saturating_sub(1),
                    title: match item.text("title") {
                        title if title.is_empty() => item.text("detail_title"),
                        title => title,
                    },
                    said: [item.text("source_content"), item.text("desc")]
                        .into_iter()
                        .find(|text| !text.is_empty())
                        .unwrap_or_default(),
                    picture: optional(picture(&item.text("image"))),
                    url,
                    at: entry.signed(time_key),
                }
            })
            .collect();
        let next = (!cursor.flag("is_end") && cursor.number("id") > 0)
            .then(|| (cursor.number("id"), cursor.signed("time")));
        NoticePage { notices, next }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Unread {
    pub replies: u32,
    pub mentions: u32,
    pub likes: u32,
    pub system: u32,
}

impl Unread {
    pub fn from_json(value: &Value) -> Unread {
        Unread {
            replies: value.number("reply") as u32,
            mentions: value.number("at") as u32,
            likes: value.number("like") as u32,
            system: value.number("sys_msg") as u32,
        }
    }

    #[must_use]
    pub fn total(self) -> u32 {
        self.replies + self.mentions + self.likes + self.system
    }

    #[must_use]
    pub fn of(self, kind: NoticeKind) -> u32 {
        match kind {
            NoticeKind::Reply => self.replies,
            NoticeKind::Mention => self.mentions,
            NoticeKind::Like => self.likes,
        }
    }

    #[must_use]
    pub fn without(mut self, kind: NoticeKind) -> Unread {
        match kind {
            NoticeKind::Reply => self.replies = 0,
            NoticeKind::Mention => self.mentions = 0,
            NoticeKind::Like => self.likes = 0,
        }
        self
    }
}
