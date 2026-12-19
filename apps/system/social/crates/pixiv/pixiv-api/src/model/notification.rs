use jiff::Timestamp;
use serde::Deserialize;
use social_kit::Rich;

use super::{nullable, timestamp};
use crate::address::Address;
use crate::ids::NotificationId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Notification {
    pub id: NotificationId,
    pub at: Timestamp,
    pub kind: u32,
    pub text: Rich,
    pub face: Option<String>,
    pub picture: Option<String>,
    pub target: Option<Address>,
    pub group: Option<String>,
    pub unread: bool,
}

#[derive(Debug, Default, Deserialize)]
struct WireContent {
    #[serde(default, deserialize_with = "nullable")]
    text: String,
    #[serde(default, deserialize_with = "nullable")]
    left_icon: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    left_image: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    right_image: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WireViewMore {
    #[serde(default, deserialize_with = "nullable")]
    unread_exists: bool,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireNotification {
    id: NotificationId,
    #[serde(default, deserialize_with = "nullable")]
    created_datetime: String,
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    kind: u32,
    #[serde(default, deserialize_with = "nullable")]
    content: WireContent,
    #[serde(default)]
    view_more: Option<WireViewMore>,
    #[serde(default, deserialize_with = "nullable")]
    target_url: String,
    #[serde(default)]
    is_read: Option<bool>,
}

impl From<WireNotification> for Notification {
    fn from(wire: WireNotification) -> Notification {
        let present = |url: Option<String>| url.filter(|url| !url.is_empty());
        let group_unread = wire
            .view_more
            .as_ref()
            .is_some_and(|more| more.unread_exists);
        Notification {
            id: wire.id,
            at: timestamp(&wire.created_datetime),
            kind: wire.kind,
            text: Rich::from_html(&wire.content.text),
            face: present(wire.content.left_image).or(present(wire.content.left_icon)),
            picture: present(wire.content.right_image),
            target: Address::parse(&wire.target_url),
            group: wire
                .view_more
                .map(|more| more.title)
                .filter(|title| !title.is_empty()),
            unread: !wire.is_read.unwrap_or(true) || group_unread,
        }
    }
}
