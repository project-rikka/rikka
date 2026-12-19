use jiff::Timestamp;
use serde::Deserialize;
use social_kit::Rich;

use super::series::WireSeriesRef;
use super::{
    AiType, Pictures, Rating, SeriesRef, Tag, User, WireTag, WireUser, nullable, tags, timestamp,
};
use crate::ids::NovelId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Novel {
    pub id: NovelId,
    pub title: String,
    pub caption: Rich,
    pub cover: Pictures,
    pub user: User,
    pub tags: Vec<Tag>,
    pub created: Timestamp,
    pub pages: u32,
    pub characters: u32,
    pub series: Option<SeriesRef>,
    pub rating: Rating,
    pub ai: AiType,
    pub original: bool,
    pub views: u64,
    pub bookmarks: u64,
    pub comments: u64,
    pub bookmarked: bool,
    pub visible: bool,
    pub muted: bool,
}

impl Novel {
    #[must_use]
    pub fn with_bookmark(&self, bookmarked: bool) -> Novel {
        let mut changed = self.clone();
        if changed.bookmarked != bookmarked {
            changed.bookmarks = match bookmarked {
                true => changed.bookmarks + 1,
                false => changed.bookmarks.saturating_sub(1),
            };
            changed.bookmarked = bookmarked;
        }
        changed
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireCover {
    #[serde(default, deserialize_with = "nullable")]
    square_medium: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    medium: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    large: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireNovel {
    id: NovelId,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    caption: String,
    #[serde(default, deserialize_with = "nullable")]
    image_urls: WireCover,
    #[serde(default, deserialize_with = "nullable")]
    user: WireUser,
    #[serde(default, deserialize_with = "nullable")]
    tags: Vec<WireTag>,
    #[serde(default, deserialize_with = "nullable")]
    create_date: String,
    #[serde(default, deserialize_with = "nullable")]
    page_count: u32,
    #[serde(default, deserialize_with = "nullable")]
    text_length: u32,
    #[serde(default, deserialize_with = "nullable")]
    series: WireSeriesRef,
    #[serde(default, deserialize_with = "nullable")]
    x_restrict: u8,
    #[serde(default, deserialize_with = "nullable")]
    novel_ai_type: u8,
    #[serde(default, deserialize_with = "nullable")]
    is_original: bool,
    #[serde(default, deserialize_with = "nullable")]
    total_view: u64,
    #[serde(default, deserialize_with = "nullable")]
    total_bookmarks: u64,
    #[serde(default, deserialize_with = "nullable")]
    total_comments: u64,
    #[serde(default, deserialize_with = "nullable")]
    is_bookmarked: bool,
    #[serde(default)]
    visible: Option<bool>,
    #[serde(default, deserialize_with = "nullable")]
    is_muted: bool,
}

impl From<WireNovel> for Novel {
    fn from(wire: WireNovel) -> Novel {
        let present = |url: Option<String>| url.filter(|url| !url.is_empty());
        Novel {
            id: wire.id,
            title: wire.title,
            caption: Rich::from_html(&wire.caption),
            cover: Pictures {
                square: present(wire.image_urls.square_medium),
                medium: present(wire.image_urls.medium),
                large: present(wire.image_urls.large),
                original: None,
            },
            user: User::from(wire.user),
            tags: tags(wire.tags),
            created: timestamp(&wire.create_date),
            pages: wire.page_count,
            characters: wire.text_length,
            series: wire.series.into_ref(),
            rating: Rating::from_restrict(wire.x_restrict),
            ai: AiType::from_code(wire.novel_ai_type),
            original: wire.is_original,
            views: wire.total_view,
            bookmarks: wire.total_bookmarks,
            comments: wire.total_comments,
            bookmarked: wire.is_bookmarked,
            visible: wire.visible.unwrap_or(true),
            muted: wire.is_muted,
        }
    }
}
