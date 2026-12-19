use jiff::Timestamp;
use serde::Deserialize;
use social_kit::Rich;

use super::series::WireSeriesRef;
use super::{AiType, Rating, SeriesRef, Tag, User, WireTag, WireUser, nullable, tags, timestamp};
use crate::ids::IllustId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum IllustKind {
    #[default]
    Illust,
    Manga,
    Ugoira,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Pictures {
    pub square: Option<String>,
    pub medium: Option<String>,
    pub large: Option<String>,
    pub original: Option<String>,
}

impl Pictures {
    #[must_use]
    pub fn thumbnail(&self) -> Option<&str> {
        self.square
            .as_deref()
            .or(self.medium.as_deref())
            .or(self.large.as_deref())
    }

    #[must_use]
    pub fn shown(&self) -> Option<&str> {
        self.large
            .as_deref()
            .or(self.medium.as_deref())
            .or(self.original.as_deref())
    }

    #[must_use]
    pub fn best(&self) -> Option<&str> {
        self.original.as_deref().or_else(|| self.shown())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Illust {
    pub id: IllustId,
    pub title: String,
    pub kind: IllustKind,
    pub caption: Rich,
    pub user: User,
    pub tags: Vec<Tag>,
    pub tools: Vec<String>,
    pub created: Timestamp,
    pub width: u32,
    pub height: u32,
    pub pages: Vec<Pictures>,
    pub rating: Rating,
    pub ai: AiType,
    pub series: Option<SeriesRef>,
    pub views: u64,
    pub bookmarks: u64,
    pub comments: u64,
    pub bookmarked: bool,
    pub visible: bool,
    pub muted: bool,
}

impl Illust {
    #[must_use]
    pub fn aspect(&self) -> f32 {
        match (self.width, self.height) {
            (0, _) | (_, 0) => 1.0,
            (width, height) => width as f32 / height as f32,
        }
    }

    #[must_use]
    pub fn cover(&self) -> Option<&Pictures> {
        self.pages.first()
    }

    #[must_use]
    pub fn with_bookmark(&self, bookmarked: bool) -> Illust {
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
struct WireUrls {
    #[serde(default, deserialize_with = "nullable")]
    square_medium: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    medium: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    large: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    original: Option<String>,
}

impl From<WireUrls> for Pictures {
    fn from(wire: WireUrls) -> Pictures {
        let present = |url: Option<String>| url.filter(|url| !url.is_empty());
        Pictures {
            square: present(wire.square_medium),
            medium: present(wire.medium),
            large: present(wire.large),
            original: present(wire.original),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireSinglePage {
    #[serde(default, deserialize_with = "nullable")]
    original_image_url: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct WireMetaPage {
    #[serde(default, deserialize_with = "nullable")]
    image_urls: WireUrls,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireIllust {
    id: IllustId,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, rename = "type", deserialize_with = "nullable")]
    kind: String,
    #[serde(default, deserialize_with = "nullable")]
    image_urls: WireUrls,
    #[serde(default, deserialize_with = "nullable")]
    caption: String,
    #[serde(default, deserialize_with = "nullable")]
    user: WireUser,
    #[serde(default, deserialize_with = "nullable")]
    tags: Vec<WireTag>,
    #[serde(default, deserialize_with = "nullable")]
    tools: Vec<String>,
    #[serde(default, deserialize_with = "nullable")]
    create_date: String,
    #[serde(default, deserialize_with = "nullable")]
    width: u32,
    #[serde(default, deserialize_with = "nullable")]
    height: u32,
    #[serde(default, deserialize_with = "nullable")]
    x_restrict: u8,
    #[serde(default, deserialize_with = "nullable")]
    illust_ai_type: u8,
    #[serde(default, deserialize_with = "nullable")]
    series: WireSeriesRef,
    #[serde(default, deserialize_with = "nullable")]
    meta_single_page: WireSinglePage,
    #[serde(default, deserialize_with = "nullable")]
    meta_pages: Vec<WireMetaPage>,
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

impl From<WireIllust> for Illust {
    fn from(wire: WireIllust) -> Illust {
        let pages = match wire.meta_pages.is_empty() {
            true => {
                let mut single = Pictures::from(wire.image_urls);
                single.original = wire
                    .meta_single_page
                    .original_image_url
                    .filter(|url| !url.is_empty());
                vec![single]
            }
            false => wire
                .meta_pages
                .into_iter()
                .map(|page| Pictures::from(page.image_urls))
                .collect(),
        };
        Illust {
            id: wire.id,
            title: wire.title,
            kind: match wire.kind.as_str() {
                "manga" => IllustKind::Manga,
                "ugoira" => IllustKind::Ugoira,
                _ => IllustKind::Illust,
            },
            caption: Rich::from_html(&wire.caption),
            user: User::from(wire.user),
            tags: tags(wire.tags),
            tools: wire.tools,
            created: timestamp(&wire.create_date),
            width: wire.width,
            height: wire.height,
            pages,
            rating: Rating::from_restrict(wire.x_restrict),
            ai: AiType::from_code(wire.illust_ai_type),
            series: wire.series.into_ref(),
            views: wire.total_view,
            bookmarks: wire.total_bookmarks,
            comments: wire.total_comments,
            bookmarked: wire.is_bookmarked,
            visible: wire.visible.unwrap_or(true),
            muted: wire.is_muted,
        }
    }
}
