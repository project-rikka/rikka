use jiff::Timestamp;
use serde::Deserialize;
use social_kit::Rich;

use super::{User, WireUser, nullable, timestamp};
use crate::ids::CommentId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Stamp {
    pub id: u64,
    pub url: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    pub id: CommentId,
    pub text: Rich,
    pub at: Timestamp,
    pub user: User,
    pub has_replies: bool,
    pub stamp: Option<Stamp>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireStamp {
    #[serde(default, deserialize_with = "nullable")]
    stamp_id: u64,
    #[serde(default, deserialize_with = "nullable")]
    stamp_url: String,
}

impl WireStamp {
    pub(crate) fn into_stamp(self) -> Option<Stamp> {
        (!self.stamp_url.is_empty()).then_some(Stamp {
            id: self.stamp_id,
            url: self.stamp_url,
        })
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireComment {
    id: CommentId,
    #[serde(default, deserialize_with = "nullable")]
    comment: String,
    #[serde(default, deserialize_with = "nullable")]
    date: String,
    #[serde(default, deserialize_with = "nullable")]
    user: WireUser,
    #[serde(default, deserialize_with = "nullable")]
    has_replies: bool,
    #[serde(default, deserialize_with = "nullable")]
    stamp: Option<WireStamp>,
}

impl From<WireComment> for Comment {
    fn from(wire: WireComment) -> Comment {
        Comment {
            id: wire.id,
            text: Rich::linked(&wire.comment),
            at: timestamp(&wire.date),
            user: User::from(wire.user),
            has_replies: wire.has_replies,
            stamp: wire.stamp.and_then(WireStamp::into_stamp),
        }
    }
}
