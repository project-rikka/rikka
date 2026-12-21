use serde_json::Value;
use twitter_core::{Notification, NotificationKind, Rich};

use crate::json::{array, at, owned, text};
use crate::parse::text::rich_text;
use crate::parse::time::stamp;
use crate::parse::tweet::post;
use crate::parse::user::user_result;

pub(crate) fn notification(entry: &str, content: &Value) -> Option<Notification> {
    let icon = text(content, &["icon"])
        .or_else(|| text(content, &["icon", "id"]))
        .unwrap_or_default();
    let message = at(content, &["rich_message"])
        .map(rich_text)
        .filter(|message| !message.is_empty())
        .or_else(|| owned(content, &["message", "text"]).map(Rich::plain))?;
    let template = at(content, &["template"]).unwrap_or(&Value::Null);
    let users = array(template, &["from_users"])
        .iter()
        .filter_map(|reference| user_result(at(reference, &["id_results"])?))
        .collect();
    let tweets = array(template, &["target_objects"])
        .iter()
        .filter_map(|reference| post(at(reference, &["id_results"])?))
        .map(|post| post.tweet)
        .collect();
    let sent = at(content, &["timestamp_ms"]).and_then(stamp);
    Some(Notification {
        id: owned(content, &["id"])
            .or_else(|| (!entry.is_empty()).then(|| entry.to_owned()))
            .or_else(|| sent.map(|sent| format!("{icon}-{}", sent.as_millisecond())))
            .unwrap_or_else(|| message.text().to_owned()),
        kind: NotificationKind::from_icon(icon),
        message,
        users,
        tweets,
        at: sent,
        url: owned(content, &["url", "url"]),
        unread: false,
    })
}
