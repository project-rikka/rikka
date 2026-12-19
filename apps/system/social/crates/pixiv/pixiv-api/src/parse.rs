use std::time::Duration;

use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::{Error, Result};
use crate::ids::UserId;
use crate::model::{
    BookmarkDetail, BookmarkTag, Comment, Illust, IllustSeries, Notification, Novel, NovelSeries,
    Profile, Rating, Stamp, Tag, TrendTag, Ugoira, UserPreview, WireIllust, WireNovel,
};
use crate::model::{
    WireBookmarkDetail, WireBookmarkTag, WireComment, WireIllustSeries, WireNotification,
    WireNovelSeries, WireStamp, WireTag, WireTrendTag, WireUgoira, WireUserDetail, WireUserPreview,
    nullable,
};
use crate::page::{Cursor, Page};

const THROTTLE: Duration = Duration::from_secs(60);
const TOKEN_REJECTIONS: [&str; 2] = ["invalid_grant", "OAuth"];
const RATE_LIMIT: &str = "Rate Limit";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Me {
    pub id: UserId,
    pub name: String,
    pub account: String,
    pub avatar: Option<String>,
    pub premium: bool,
    pub allowed: Rating,
}

fn list<W, T>(value: &Value, key: &str) -> Vec<T>
where
    W: DeserializeOwned,
    T: From<W>,
{
    let Some(items) = value.get(key).and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| match W::deserialize(item) {
            Ok(wire) => Some(T::from(wire)),
            Err(error) => {
                tracing::debug!("skipped an unreadable pixiv {key} entry: {error}");
                None
            }
        })
        .collect()
}

fn one<W, T>(value: &Value, key: &str) -> Result<T>
where
    W: DeserializeOwned,
    T: From<W>,
{
    let found = value
        .get(key)
        .ok_or_else(|| Error::Unreadable(format!("the answer has no {key}")))?;
    W::deserialize(found)
        .map(T::from)
        .map_err(|error| Error::Unreadable(format!("{key}: {error}")))
}

fn next(value: &Value) -> Option<Cursor> {
    value
        .get("next_url")
        .and_then(Value::as_str)
        .filter(|url| !url.is_empty())
        .map(|url| Cursor(url.to_owned()))
}

pub fn illusts(value: &Value) -> Page<Illust> {
    let items = list::<WireIllust, Illust>(value, "illusts")
        .into_iter()
        .filter(|illust| illust.visible)
        .collect();
    Page::new(items, next(value))
}

pub fn ranking_illusts(value: &Value) -> Vec<Illust> {
    list::<WireIllust, Illust>(value, "ranking_illusts")
        .into_iter()
        .filter(|illust| illust.visible)
        .collect()
}

pub fn novels(value: &Value) -> Page<Novel> {
    let items = list::<WireNovel, Novel>(value, "novels")
        .into_iter()
        .filter(|novel| novel.visible)
        .collect();
    Page::new(items, next(value))
}

pub fn ranking_novels(value: &Value) -> Vec<Novel> {
    list::<WireNovel, Novel>(value, "ranking_novels")
        .into_iter()
        .filter(|novel| novel.visible)
        .collect()
}

pub fn illust(value: &Value) -> Result<Illust> {
    one::<WireIllust, Illust>(value, "illust")
}

pub fn novel(value: &Value) -> Result<Novel> {
    one::<WireNovel, Novel>(value, "novel")
}

pub fn user_previews(value: &Value) -> Page<UserPreview> {
    Page::new(
        list::<WireUserPreview, UserPreview>(value, "user_previews"),
        next(value),
    )
}

pub fn profile(value: &Value) -> Result<Profile> {
    WireUserDetail::deserialize(value)
        .map(Profile::from)
        .map_err(Error::unreadable)
}

pub fn comments(value: &Value) -> Page<Comment> {
    Page::new(list::<WireComment, Comment>(value, "comments"), next(value))
}

pub fn comment(value: &Value) -> Result<Comment> {
    one::<WireComment, Comment>(value, "comment")
}

pub fn notifications(value: &Value) -> Page<Notification> {
    Page::new(
        list::<WireNotification, Notification>(value, "notifications"),
        next(value),
    )
}

pub fn bookmark_detail(value: &Value) -> Result<BookmarkDetail> {
    one::<WireBookmarkDetail, BookmarkDetail>(value, "bookmark_detail")
}

pub fn bookmark_tags(value: &Value) -> Page<BookmarkTag> {
    Page::new(
        list::<WireBookmarkTag, BookmarkTag>(value, "bookmark_tags"),
        next(value),
    )
}

pub fn trend_tags(value: &Value) -> Vec<TrendTag> {
    list::<WireTrendTag, TrendTag>(value, "trend_tags")
}

pub fn autocomplete(value: &Value) -> Vec<Tag> {
    list::<WireTag, Tag>(value, "tags")
        .into_iter()
        .filter(|tag| !tag.name.is_empty())
        .collect()
}

pub fn ugoira(value: &Value) -> Result<Ugoira> {
    let ugoira: Ugoira = one::<WireUgoira, Ugoira>(value, "ugoira_metadata")?;
    match ugoira.zip.is_empty() || ugoira.frames.is_empty() {
        true => Err(Error::Unreadable("the animation has no frames".to_owned())),
        false => Ok(ugoira),
    }
}

pub fn illust_series(value: &Value) -> Result<(IllustSeries, Page<Illust>)> {
    let series = one::<WireIllustSeries, IllustSeries>(value, "illust_series_detail")?;
    Ok((series, illusts(value)))
}

pub fn novel_series(value: &Value) -> Result<(NovelSeries, Page<Novel>)> {
    let series = one::<WireNovelSeries, NovelSeries>(value, "novel_series_detail")?;
    Ok((series, novels(value)))
}

pub fn stamps(value: &Value) -> Vec<Stamp> {
    let Some(items) = value.get("stamps").and_then(Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| WireStamp::deserialize(item).ok())
        .filter_map(WireStamp::into_stamp)
        .collect()
}

#[derive(Debug, Default, Deserialize)]
struct WireAvatars {
    #[serde(default, deserialize_with = "nullable")]
    px_170x170: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    px_50x50: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WireMe {
    id: UserId,
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    account: String,
    #[serde(default, deserialize_with = "nullable")]
    profile_image_urls: WireAvatars,
    #[serde(default, deserialize_with = "nullable")]
    is_premium: bool,
    #[serde(default, deserialize_with = "nullable")]
    x_restrict: u8,
}

pub fn me(token: &Value) -> Result<Me> {
    let wire = one::<WireMe, WireMe>(token, "user")?;
    Ok(Me {
        id: wire.id,
        name: wire.name,
        account: wire.account,
        avatar: wire
            .profile_image_urls
            .px_170x170
            .or(wire.profile_image_urls.px_50x50)
            .filter(|url| !url.is_empty()),
        premium: wire.is_premium,
        allowed: Rating::from_restrict(wire.x_restrict),
    })
}

#[must_use]
pub fn is_token_rejected(status: u16, body: &str) -> bool {
    status == 400 && TOKEN_REJECTIONS.iter().any(|marker| body.contains(marker))
}

#[must_use]
pub fn oauth_reason(body: &Value) -> Option<&str> {
    body.pointer("/errors/system/message")
        .and_then(Value::as_str)
        .filter(|message| !message.is_empty())
}

#[must_use]
pub fn failure(status: u16, body: &str) -> Error {
    let message = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|value| {
            let error = value.get("error")?;
            ["user_message", "message", "reason"]
                .iter()
                .filter_map(|key| error.get(*key).and_then(Value::as_str))
                .find(|text| !text.is_empty())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| format!("HTTP {status}"));
    match status {
        401 => Error::SignedOut(message),
        404 => Error::Missing(message),
        429 => Error::Throttled(THROTTLE),
        403 if message.contains(RATE_LIMIT) => Error::Throttled(THROTTLE),
        _ if is_token_rejected(status, body) => Error::SignedOut(message),
        _ => Error::Refused { status, message },
    }
}
