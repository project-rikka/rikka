use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::ids::{Mid, RoomId};
use crate::json::{Fields, optional, picture};
use crate::sign::WbiKeys;
use crate::video::Owner;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Me {
    pub mid: Mid,
    pub name: String,
    pub face: String,
    pub level: u8,
    pub premium: bool,
    pub coins: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Nav {
    pub me: Option<Me>,
    pub wbi: Option<WbiKeys>,
}

impl Nav {
    pub fn from_json(value: &Value) -> Nav {
        let wbi = value.at("wbi_img");
        let wbi = WbiKeys::from_urls(&wbi.text("img_url"), &wbi.text("sub_url"));
        let me = value.flag("isLogin").then(|| Me {
            mid: Mid::new(value.number("mid")),
            name: value.text("uname"),
            face: picture(&value.text("face")),
            level: value
                .path(&["level_info", "current_level"])
                .as_u64()
                .unwrap_or_default() as u8,
            premium: value.number("vipStatus") == 1,
            coins: value.decimal("money"),
        });
        Nav { me, wbi }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct UserCard {
    pub owner: Owner,
    pub sign: String,
    pub fans: u64,
    pub videos: u64,
    pub level: u8,
    pub verified: Option<String>,
    pub following: bool,
}

impl UserCard {
    pub(crate) fn from_search(value: &Value) -> Option<UserCard> {
        let mid = value.number("mid");
        (mid > 0).then(|| UserCard {
            owner: Owner {
                mid: Mid::new(mid),
                name: crate::json::plain(&value.text("uname")),
                face: picture(&value.text("upic")),
            },
            sign: value.text("usign"),
            fans: value.number("fans"),
            videos: value.number("videos"),
            level: value.number("level") as u8,
            verified: optional(
                value
                    .path(&["official_verify", "desc"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
            following: false,
        })
    }

    pub(crate) fn from_relation(value: &Value) -> Option<UserCard> {
        let mid = value.number("mid");
        (mid > 0).then(|| UserCard {
            owner: Owner::from_json(value),
            sign: value.text("sign"),
            fans: 0,
            videos: 0,
            level: 0,
            verified: optional(
                value
                    .path(&["official_verify", "desc"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
            following: value.number("attribute") >= 2,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SpaceLive {
    pub room: RoomId,
    pub title: String,
    pub cover: String,
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Space {
    pub owner: Owner,
    pub sign: String,
    pub level: u8,
    pub fans: u64,
    pub following_count: u64,
    pub likes: u64,
    pub following: bool,
    pub follows_me: bool,
    pub verified: Option<String>,
    pub premium: bool,
    pub banner: Option<String>,
    pub live: Option<SpaceLive>,
    pub videos: u64,
}

impl Space {
    pub fn from_json(value: &Value) -> crate::Result<Space> {
        let card = value.at("card");
        let mid = card.number("mid");
        if mid == 0 {
            return Err(crate::Error::Missing("user".to_owned()));
        }
        let live = value.at("live");
        let room = live.number("roomid");
        Ok(Space {
            owner: Owner {
                mid: Mid::new(mid),
                name: card.text("name"),
                face: picture(&card.text("face")),
            },
            sign: card.text("sign"),
            level: card
                .path(&["level_info", "current_level"])
                .as_u64()
                .unwrap_or_default() as u8,
            fans: card.number("fans"),
            following_count: card.number("attention"),
            likes: card
                .path(&["likes", "like_num"])
                .as_u64()
                .unwrap_or_default(),
            following: card.path(&["relation", "is_follow"]).as_u64() == Some(1),
            follows_me: card.path(&["relation", "is_followed"]).as_u64() == Some(1),
            verified: optional(
                card.path(&["official_verify", "desc"])
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            ),
            premium: card.path(&["vip", "vipStatus"]).as_u64() == Some(1),
            banner: optional(picture(
                value
                    .path(&["images", "imgUrl"])
                    .as_str()
                    .unwrap_or_default(),
            )),
            live: (room > 0).then(|| SpaceLive {
                room: RoomId::new(room),
                title: live.text("title"),
                cover: picture(&live.text("cover")),
                live: live.number("liveStatus") == 1,
            }),
            videos: value
                .path(&["archive", "count"])
                .as_u64()
                .unwrap_or_default(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpaceOrder {
    Newest,
    Popular,
}

impl SpaceOrder {
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            SpaceOrder::Newest => "pubdate",
            SpaceOrder::Popular => "click",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Folder {
    pub id: crate::ids::FolderId,
    pub title: String,
    pub count: u32,
    pub cover: String,
    pub contains: bool,
    pub private: bool,
}

impl Folder {
    pub(crate) fn from_json(value: &Value) -> Folder {
        Folder {
            id: crate::ids::FolderId::new(value.number("id")),
            title: value.text("title"),
            count: value.number("media_count") as u32,
            cover: picture(&value.text("cover")),
            contains: value.flag("fav_state"),
            private: value.number("attr") & 1 == 1,
        }
    }

    pub fn list(value: &Value) -> Vec<Folder> {
        value.items("list").iter().map(Folder::from_json).collect()
    }
}
