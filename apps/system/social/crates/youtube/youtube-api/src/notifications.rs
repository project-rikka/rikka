use std::time::Duration;

use rikka_innertube::Walk;
use serde_json::Value;

use crate::items::{continuation_token, text, thumbnails};
use crate::model::Thumbnails;

const ORIGIN: &str = "https://www.youtube.com";
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const WEEK: u64 = 7 * DAY;
const MONTH: u64 = 30 * DAY;
const YEAR: u64 = 365 * DAY;
const UNITS: &[(&[&str], u64)] = &[
    (&["second", "秒"], 1),
    (&["minute", "分"], MINUTE),
    (&["hour", "時間", "小时", "小時"], HOUR),
    (&["week", "週間", "周", "週"], WEEK),
    (&["month", "か月", "ヶ月", "カ月", "个月", "個月"], MONTH),
    (&["year", "年"], YEAR),
    (&["day", "日", "天"], DAY),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
    pub id: String,
    pub message: String,
    pub sent: String,
    pub age: Option<Duration>,
    pub face: Thumbnails,
    pub picture: Thumbnails,
    pub url: Option<String>,
    pub opening: Option<String>,
    pub read: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notifications {
    pub items: Vec<Notification>,
    pub continuation: Option<String>,
}

impl Notifications {
    #[must_use]
    pub fn from_response(answer: &Value) -> Notifications {
        Notifications {
            items: answer
                .every("notificationRenderer")
                .into_iter()
                .filter_map(notification)
                .collect(),
            continuation: answer.first("continuationItemRenderer").and_then(|more| {
                more.text_at(&[
                    "continuationEndpoint",
                    "getNotificationMenuEndpoint",
                    "ctoken",
                ])
                .map(str::to_owned)
                .or_else(|| continuation_token(more))
            }),
        }
    }

    #[must_use]
    pub fn unseen_from_response(answer: &Value) -> u32 {
        answer
            .at(&["unseenCount"])
            .or_else(|| {
                answer
                    .first("updateNotificationsUnseenCountAction")
                    .and_then(|action| action.at(&["unseenCount"]))
            })
            .and_then(Value::as_u64)
            .map_or(0, |count| count.min(u64::from(u32::MAX)) as u32)
    }
}

fn notification(value: &Value) -> Option<Notification> {
    let id = value.text_at(&["notificationId"])?.to_owned();
    let message = text(value.get("shortMessage"))?;
    let sent = text(value.get("sentTimeText")).unwrap_or_default();
    Some(Notification {
        id,
        message,
        age: age(&sent),
        sent,
        face: thumbnails(value.get("thumbnail")),
        picture: thumbnails(value.get("videoThumbnail")),
        url: value
            .text_at(&[
                "navigationEndpoint",
                "commandMetadata",
                "webCommandMetadata",
                "url",
            ])
            .map(|url| match url.starts_with('/') {
                true => format!("{ORIGIN}{url}"),
                false => url.to_owned(),
            }),
        opening: value
            .text_at(&[
                "recordClickEndpoint",
                "recordNotificationInteractionsEndpoint",
                "serializedInteractionsRequest",
            ])
            .map(str::to_owned),
        read: value.at(&["read"]).and_then(Value::as_bool).unwrap_or(true),
    })
}

fn age(sent: &str) -> Option<Duration> {
    let lowered = sent.to_lowercase();
    let (_, unit) = UNITS
        .iter()
        .find(|(words, _)| words.iter().any(|word| lowered.contains(word)))?;
    let digits: String = lowered
        .chars()
        .skip_while(|character| !character.is_ascii_digit())
        .take_while(|character| character.is_ascii_digit() || *character == ',')
        .filter(char::is_ascii_digit)
        .collect();
    let count = match digits.is_empty() {
        true => 1,
        false => digits.parse::<u64>().ok()?,
    };
    Some(Duration::from_secs(count.saturating_mul(*unit)))
}
