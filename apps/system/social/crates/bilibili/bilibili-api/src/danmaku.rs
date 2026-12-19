use std::time::Duration;

use prost::Message;

use crate::error::{Error, Result};

pub const SEGMENT: Duration = Duration::from_secs(360);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mode {
    Scroll,
    Bottom,
    Top,
    Reverse,
    Advanced,
    Code,
    Bas,
}

impl Mode {
    fn from_code(code: i32) -> Mode {
        match code {
            4 => Mode::Bottom,
            5 => Mode::Top,
            6 => Mode::Reverse,
            7 => Mode::Advanced,
            8 => Mode::Code,
            9 => Mode::Bas,
            _ => Mode::Scroll,
        }
    }

    #[must_use]
    pub fn code(self) -> u32 {
        match self {
            Mode::Scroll => 1,
            Mode::Bottom => 4,
            Mode::Top => 5,
            Mode::Reverse => 6,
            Mode::Advanced => 7,
            Mode::Code => 8,
            Mode::Bas => 9,
        }
    }

    #[must_use]
    pub fn is_shown(self) -> bool {
        matches!(
            self,
            Mode::Scroll | Mode::Bottom | Mode::Top | Mode::Reverse
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Danmaku {
    pub id: u64,
    pub at: Duration,
    pub mode: Mode,
    pub size: u32,
    pub color: u32,
    pub text: String,
    pub weight: u8,
    pub sender: String,
    pub sent: i64,
    pub highlighted: bool,
}

#[derive(Clone, PartialEq, Message)]
struct SegmentReply {
    #[prost(message, repeated, tag = "1")]
    elems: Vec<Element>,
}

#[derive(Clone, PartialEq, Message)]
struct Element {
    #[prost(int64, tag = "1")]
    id: i64,
    #[prost(int32, tag = "2")]
    progress: i32,
    #[prost(int32, tag = "3")]
    mode: i32,
    #[prost(int32, tag = "4")]
    fontsize: i32,
    #[prost(uint32, tag = "5")]
    color: u32,
    #[prost(string, tag = "6")]
    mid_hash: String,
    #[prost(string, tag = "7")]
    content: String,
    #[prost(int64, tag = "8")]
    ctime: i64,
    #[prost(int32, tag = "9")]
    weight: i32,
    #[prost(int32, tag = "13")]
    attr: i32,
}

const HIGH_LIKES: i32 = 1 << 2;

pub fn segment(bytes: &[u8]) -> Result<Vec<Danmaku>> {
    let reply = SegmentReply::decode(bytes).map_err(Error::unreadable)?;
    let mut danmaku: Vec<Danmaku> = reply
        .elems
        .into_iter()
        .filter(|element| !element.content.trim().is_empty())
        .map(|element| Danmaku {
            id: element.id.max(0) as u64,
            at: Duration::from_millis(element.progress.max(0) as u64),
            mode: Mode::from_code(element.mode),
            size: element.fontsize.clamp(12, 64) as u32,
            color: element.color & 0x00FF_FFFF,
            text: element.content,
            weight: element.weight.clamp(0, 10) as u8,
            sender: element.mid_hash,
            sent: element.ctime,
            highlighted: element.attr & HIGH_LIKES != 0,
        })
        .collect();
    danmaku.sort_by_key(|item| (item.at, item.id));
    Ok(danmaku)
}

#[must_use]
pub fn segment_of(moment: Duration) -> u32 {
    (moment.as_secs() / SEGMENT.as_secs()) as u32 + 1
}
