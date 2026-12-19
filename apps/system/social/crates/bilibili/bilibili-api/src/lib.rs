mod address;
mod comment;
pub mod danmaku;
mod dynamic;
mod error;
mod feed;
mod ids;
mod json;
pub mod live;
mod login;
mod message;
mod play;
mod request;
mod rich;
pub mod sign;
mod user;
mod video;

pub use address::Address;
pub use comment::{Comment, CommentPage, CommentSort, Content, Emote, Image, Member, ReplyPage};
pub use danmaku::{Danmaku, Mode};
pub use dynamic::{Body as DynamicBody, Dynamic, DynamicStat};
pub use error::{Error, Result};
pub use feed::{Cursor, Entry, Listing, SearchKind, SearchOrder, Source, Zone};
pub use ids::{Aid, Bvid, Cid, FolderId, Mid, RoomId, Rpid, Thread};
pub use json::{envelope, parse_body, picture, sized_picture};
pub use live::{DanmuInfo, LiveDanmaku, LiveEvent, LivePlay, LiveQuality, LiveRoom, SuperChat};
pub use login::{Credentials, Poll, QrCode, Tokens, activation_payload, refresh_csrf};
pub use message::{
    ChatMessage, ChatPage, Conversation, Notice, NoticeKind, NoticePage, Said, Unread, user_cards,
};
pub use play::{
    AudioTrack, Codec, Locked, PLAY_REFERER, Pick, PlayInfo, Quality, Sound,
    Source as StreamSource, VideoTrack,
};
pub use request::{Body, Csrf, Method, Request, Signing};
pub use user::{Folder, Me, Nav, Space, SpaceLive, SpaceOrder, UserCard};
pub use video::{
    Chapter, Collection, Cue, Owner, Part, PlayerInfo, Relation, Rights, Stat, Subtitle,
    SubtitleTrack, Video, VideoDetail,
};

pub const USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:146.0) Gecko/20100101 Firefox/146.0";
pub const APP_USER_AGENT: &str = "Mozilla/5.0 BiliDroid/8.43.0 (bbcallen@gmail.com) os/android model/android mobi_app/android build/8430300 channel/master innerVer/8430300 osVer/15 network/2";

pub fn suggestions(value: &serde_json::Value) -> Vec<String> {
    use json::Fields;
    value
        .path(&["result", "tag"])
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .map(|tag| tag.text("value"))
        .filter(|tag| !tag.is_empty())
        .collect()
}
