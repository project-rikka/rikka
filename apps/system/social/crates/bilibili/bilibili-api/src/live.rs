use std::io::Read;

use serde_json::{Value, json};

use crate::error::{Error, Result};
use crate::ids::{Mid, RoomId};
use crate::json::{Fields, optional, picture, plain};
use crate::video::Owner;

pub const LIVE_REFERER: &str = "https://live.bilibili.com/";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiveRoom {
    pub room: RoomId,
    pub anchor: Owner,
    pub title: String,
    pub cover: String,
    pub area: String,
    pub audience: String,
    pub live: bool,
}

impl LiveRoom {
    pub(crate) fn from_card(value: &Value) -> Option<LiveRoom> {
        let room = value.number("roomid").max(value.number("room_id"));
        if room == 0 {
            return None;
        }
        let first = |keys: &[&str]| {
            keys.iter()
                .map(|key| value.text(key))
                .find(|text| !text.is_empty())
                .unwrap_or_default()
        };
        let audience = optional(
            value
                .path(&["watched_show", "text_large"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        )
        .or_else(|| optional(value.text("text_small")))
        .unwrap_or_else(|| {
            let online = value.number("online");
            if online > 0 {
                online.to_string()
            } else {
                String::new()
            }
        });
        Some(LiveRoom {
            room: RoomId::new(room),
            anchor: Owner {
                mid: Mid::new(value.number("uid")),
                name: first(&["uname"]),
                face: picture(&first(&["face", "uface"])),
            },
            title: plain(&value.text("title")),
            cover: picture(&first(&[
                "user_cover",
                "room_cover",
                "cover",
                "system_cover",
                "keyframe",
            ])),
            area: first(&["area_v2_name", "area_name_v2", "area_name", "cate_name"]),
            audience,
            live: !value
                .get("live_status")
                .is_some_and(|status| crate::json::number(status) != 1),
        })
    }

    pub fn from_info(value: &Value) -> Result<LiveRoom> {
        let info = value.at("room_info");
        let base = value.path(&["anchor_info", "base_info"]);
        let room = info.number("room_id");
        if room == 0 {
            return Err(Error::Missing("live room".to_owned()));
        }
        Ok(LiveRoom {
            room: RoomId::new(room),
            anchor: Owner {
                mid: Mid::new(info.number("uid")),
                name: base.text("uname"),
                face: picture(&base.text("face")),
            },
            title: info.text("title"),
            cover: picture(&match info.text("cover") {
                cover if cover.is_empty() => info.text("keyframe"),
                cover => cover,
            }),
            area: info.text("area_name"),
            audience: value
                .path(&["watched_show", "text_large"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            live: info.number("live_status") == 1,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiveQuality {
    pub qn: u32,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LivePlay {
    pub room: RoomId,
    pub live: bool,
    pub url: Option<String>,
    pub qn: u32,
    pub qualities: Vec<LiveQuality>,
}

const STREAMS: [(&str, &str); 3] = [
    ("http_stream", "flv"),
    ("http_hls", "fmp4"),
    ("http_hls", "ts"),
];

impl LivePlay {
    pub fn from_json(value: &Value) -> LivePlay {
        let playurl = value.path(&["playurl_info", "playurl"]);
        let labels: Vec<LiveQuality> = playurl
            .items("g_qn_desc")
            .iter()
            .map(|quality| LiveQuality {
                qn: quality.number("qn") as u32,
                label: quality.text("desc"),
            })
            .collect();
        let mut chosen: Option<(String, u32, Vec<u32>)> = None;
        'search: for (protocol, format) in STREAMS {
            for stream in playurl
                .items("stream")
                .iter()
                .filter(|stream| stream.text("protocol_name") == protocol)
            {
                for container in stream
                    .items("format")
                    .iter()
                    .filter(|container| container.text("format_name") == format)
                {
                    let codecs = container.items("codec");
                    let codec = codecs
                        .iter()
                        .find(|codec| codec.text("codec_name") == "avc")
                        .or(codecs.first());
                    let Some(codec) = codec else {
                        continue;
                    };
                    let mut infos: Vec<&Value> = codec.items("url_info").iter().collect();
                    infos.sort_by_key(|info| info.text("host").contains("mcdn"));
                    if let Some(info) = infos.first() {
                        let url = format!(
                            "{}{}{}",
                            info.text("host"),
                            codec.text("base_url"),
                            info.text("extra")
                        );
                        let accepted = codec
                            .items("accept_qn")
                            .iter()
                            .map(|qn| crate::json::number(qn) as u32)
                            .collect();
                        chosen = Some((url, codec.number("current_qn") as u32, accepted));
                        break 'search;
                    }
                }
            }
        }
        let (url, qn, accepted) = match chosen {
            Some((url, qn, accepted)) => (Some(url), qn, accepted),
            None => (None, 0, Vec::new()),
        };
        LivePlay {
            room: RoomId::new(value.number("room_id")),
            live: value.number("live_status") == 1,
            url,
            qn,
            qualities: labels
                .into_iter()
                .filter(|quality| accepted.contains(&quality.qn))
                .collect(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct DanmuInfo {
    pub token: String,
    pub hosts: Vec<String>,
}

impl DanmuInfo {
    pub fn from_json(value: &Value) -> DanmuInfo {
        let mut hosts: Vec<String> = value
            .items("host_list")
            .iter()
            .map(|host| {
                format!(
                    "wss://{}:{}/sub",
                    host.text("host"),
                    host.number("wss_port")
                )
            })
            .collect();
        hosts.push("wss://broadcastlv.chat.bilibili.com:443/sub".to_owned());
        hosts.dedup();
        DanmuInfo {
            token: value.text("token"),
            hosts,
        }
    }
}

const HEADER: usize = 16;
const OP_HEARTBEAT: u32 = 2;
const OP_HEARTBEAT_REPLY: u32 = 3;
const OP_MESSAGE: u32 = 5;
const OP_AUTH: u32 = 7;
const OP_AUTH_REPLY: u32 = 8;
const PLAIN: u16 = 0;
const SMALL: u16 = 1;
const ZLIB: u16 = 2;
const BROTLI: u16 = 3;
const MOST_INFLATED: u64 = 16 * 1024 * 1024;

fn packet(version: u16, op: u32, body: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(HEADER + body.len());
    bytes.extend_from_slice(&((HEADER + body.len()) as u32).to_be_bytes());
    bytes.extend_from_slice(&(HEADER as u16).to_be_bytes());
    bytes.extend_from_slice(&version.to_be_bytes());
    bytes.extend_from_slice(&op.to_be_bytes());
    bytes.extend_from_slice(&1u32.to_be_bytes());
    bytes.extend_from_slice(body);
    bytes
}

#[must_use]
pub fn auth_packet(room: RoomId, uid: Mid, buvid: &str, token: &str) -> Vec<u8> {
    let body = json!({
        "uid": uid.get(),
        "roomid": room.get(),
        "protover": BROTLI,
        "buvid": buvid,
        "platform": "web",
        "type": 2,
        "key": token,
    });
    packet(SMALL, OP_AUTH, body.to_string().as_bytes())
}

#[must_use]
pub fn heartbeat_packet() -> Vec<u8> {
    packet(SMALL, OP_HEARTBEAT, b"[object Object]")
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct LiveDanmaku {
    pub uid: Mid,
    pub name: String,
    pub text: String,
    pub color: u32,
    pub emote: Option<String>,
    pub medal: Option<(String, u8)>,
    pub at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SuperChat {
    pub id: u64,
    pub name: String,
    pub face: String,
    pub text: String,
    pub price: u64,
    pub color: String,
    pub ends_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum LiveEvent {
    Joined,
    Danmaku(LiveDanmaku),
    SuperChat(SuperChat),
    Gift {
        name: String,
        gift: String,
        count: u64,
        action: String,
    },
    Guard {
        name: String,
        gift: String,
        count: u64,
    },
    Watched(String),
    Online(u64),
    Likes(u64),
    Popularity(u32),
    Started,
    Ended,
    Retitled(String),
    Warning(String),
}

pub fn decode(bytes: &[u8]) -> Result<Vec<LiveEvent>> {
    let mut events = Vec::new();
    decode_into(bytes, &mut events, 0)?;
    Ok(events)
}

fn decode_into(mut bytes: &[u8], events: &mut Vec<LiveEvent>, depth: u8) -> Result<()> {
    while bytes.len() >= HEADER {
        let total = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        let header = u16::from_be_bytes([bytes[4], bytes[5]]) as usize;
        let version = u16::from_be_bytes([bytes[6], bytes[7]]);
        let op = u32::from_be_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        if total < header || header < HEADER || total > bytes.len() {
            return Err(Error::Unreadable("broken live packet".to_owned()));
        }
        let body = &bytes[header..total];
        match (op, version) {
            (OP_MESSAGE, ZLIB | BROTLI) if depth == 0 => {
                let inflated = inflate(version, body)?;
                decode_into(&inflated, events, depth + 1)?;
            }
            (OP_MESSAGE, PLAIN | SMALL) => {
                if let Ok(value) = serde_json::from_slice::<Value>(body)
                    && let Some(event) = event(&value)
                {
                    events.push(event);
                }
            }
            (OP_HEARTBEAT_REPLY, _) if body.len() >= 4 => {
                events.push(LiveEvent::Popularity(u32::from_be_bytes([
                    body[0], body[1], body[2], body[3],
                ])));
            }
            (OP_AUTH_REPLY, _) => {
                let value: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
                match value.signed("code") {
                    0 => events.push(LiveEvent::Joined),
                    code => return Err(Error::from_code(code, "live authentication failed")),
                }
            }
            _ => {}
        }
        bytes = &bytes[total..];
    }
    Ok(())
}

fn inflate(version: u16, body: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let read = match version {
        ZLIB => flate2::read::ZlibDecoder::new(body)
            .take(MOST_INFLATED)
            .read_to_end(&mut out),
        _ => brotli_decompressor::Decompressor::new(body, 4096)
            .take(MOST_INFLATED)
            .read_to_end(&mut out),
    };
    read.map_err(Error::unreadable)?;
    Ok(out)
}

fn event(value: &Value) -> Option<LiveEvent> {
    let command = value.text("cmd");
    let command = command.split(':').next().unwrap_or_default();
    let data = value.at("data");
    Some(match command {
        "DANMU_MSG" => {
            let info = value.items("info");
            let meta = info.first()?;
            let user = info.get(2)?;
            let medal = info
                .get(3)
                .and_then(Value::as_array)
                .filter(|medal| medal.len() >= 2);
            LiveDanmaku {
                uid: Mid::new(crate::json::number(user.get(0).unwrap_or(&Value::Null))),
                name: crate::json::text(user.get(1).unwrap_or(&Value::Null)),
                text: crate::json::text(info.get(1).unwrap_or(&Value::Null)),
                color: crate::json::number(meta.get(3).unwrap_or(&Value::Null)) as u32,
                emote: meta
                    .get(13)
                    .filter(|emote| emote.is_object())
                    .map(|emote| picture(&emote.text("url")))
                    .filter(|url| !url.is_empty()),
                medal: medal.map(|medal| {
                    (
                        crate::json::text(&medal[1]),
                        crate::json::number(&medal[0]) as u8,
                    )
                }),
                at: meta.get(4).map_or(0, |at| crate::json::number(at) as i64),
            }
            .into()
        }
        "SUPER_CHAT_MESSAGE" => LiveEvent::SuperChat(SuperChat {
            id: data.number("id"),
            name: data
                .path(&["user_info", "uname"])
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            face: picture(
                data.path(&["user_info", "face"])
                    .as_str()
                    .unwrap_or_default(),
            ),
            text: data.text("message"),
            price: data.number("price"),
            color: data.text("background_bottom_color"),
            ends_at: data.signed("end_time"),
        }),
        "SEND_GIFT" => LiveEvent::Gift {
            name: data.text("uname"),
            gift: data.text("giftName"),
            count: data.number("num"),
            action: data.text("action"),
        },
        "GUARD_BUY" => LiveEvent::Guard {
            name: data.text("username"),
            gift: data.text("gift_name"),
            count: data.number("num"),
        },
        "WATCHED_CHANGE" => LiveEvent::Watched(data.text("text_large")),
        "ONLINE_RANK_COUNT" => {
            LiveEvent::Online(data.number("online_count").max(data.number("count")))
        }
        "LIKE_INFO_V3_UPDATE" => LiveEvent::Likes(data.number("click_count")),
        "LIVE" => LiveEvent::Started,
        "PREPARING" => LiveEvent::Ended,
        "ROOM_CHANGE" => LiveEvent::Retitled(data.text("title")),
        "WARNING" | "CUT_OFF" => LiveEvent::Warning(value.text("msg")),
        _ => return None,
    })
}

impl From<LiveDanmaku> for LiveEvent {
    fn from(danmaku: LiveDanmaku) -> LiveEvent {
        LiveEvent::Danmaku(danmaku)
    }
}
