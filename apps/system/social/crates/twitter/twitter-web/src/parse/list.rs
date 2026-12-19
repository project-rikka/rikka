use serde_json::Value;
use twitter_core::{List, ListId};

use crate::json::{at, flag, id as read_id, number, owned, text};
use crate::parse::user::user_result;

pub(crate) fn list(value: &Value) -> Option<List> {
    let id: ListId = read_id(value, &["rest_id"]).or_else(|| read_id(value, &["id_str"]))?;
    let mut list = List::new(id, owned(value, &["name"])?);
    list.description = owned(value, &["description"]).unwrap_or_default();
    list.members = number(value, &["member_count"]);
    list.subscribers = number(value, &["subscriber_count"]);
    list.private = matches!(
        text(value, &["mode"]).or_else(|| text(value, &["accessibility"])),
        Some("Private" | "private")
    );
    list.owner = at(value, &["owner_results"])
        .or_else(|| at(value, &["user_results"]))
        .and_then(user_result);
    list.banner = owned(
        value,
        &[
            "custom_banner_media_results",
            "result",
            "media_info",
            "original_img_url",
        ],
    )
    .or_else(|| {
        owned(
            value,
            &["default_banner_media", "media_info", "original_img_url"],
        )
    });
    list.following = flag(value, &["following"]);
    list.pinned = flag(value, &["pinning"]);
    Some(list)
}
