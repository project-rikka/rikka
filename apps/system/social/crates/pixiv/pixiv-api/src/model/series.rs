use serde::Deserialize;
use social_kit::Rich;

use super::{User, WireUser, nullable};
use crate::ids::SeriesId;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SeriesRef {
    pub id: SeriesId,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IllustSeries {
    pub id: SeriesId,
    pub title: String,
    pub caption: Rich,
    pub cover: Option<String>,
    pub count: u32,
    pub user: User,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NovelSeries {
    pub id: SeriesId,
    pub title: String,
    pub caption: Rich,
    pub count: u32,
    pub characters: u64,
    pub concluded: bool,
    pub user: User,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireSeriesRef {
    #[serde(default, deserialize_with = "nullable")]
    id: Option<SeriesId>,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
}

impl WireSeriesRef {
    pub(crate) fn into_ref(self) -> Option<SeriesRef> {
        self.id.map(|id| SeriesRef {
            id,
            title: self.title,
        })
    }
}

#[derive(Debug, Default, Deserialize)]
struct WireCover {
    #[serde(default, deserialize_with = "nullable")]
    medium: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireIllustSeries {
    id: SeriesId,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    caption: String,
    #[serde(default, deserialize_with = "nullable")]
    cover_image_urls: WireCover,
    #[serde(default, deserialize_with = "nullable")]
    series_work_count: u32,
    #[serde(default, deserialize_with = "nullable")]
    user: WireUser,
}

impl From<WireIllustSeries> for IllustSeries {
    fn from(wire: WireIllustSeries) -> IllustSeries {
        IllustSeries {
            id: wire.id,
            title: wire.title,
            caption: Rich::from_html(&wire.caption),
            cover: wire.cover_image_urls.medium.filter(|url| !url.is_empty()),
            count: wire.series_work_count,
            user: User::from(wire.user),
        }
    }
}

#[derive(Debug, Deserialize)]
pub(crate) struct WireNovelSeries {
    id: SeriesId,
    #[serde(default, deserialize_with = "nullable")]
    title: String,
    #[serde(default, deserialize_with = "nullable")]
    caption: String,
    #[serde(default, deserialize_with = "nullable")]
    content_count: u32,
    #[serde(default, deserialize_with = "nullable")]
    total_character_count: u64,
    #[serde(default, deserialize_with = "nullable")]
    is_concluded: bool,
    #[serde(default, deserialize_with = "nullable")]
    user: WireUser,
}

impl From<WireNovelSeries> for NovelSeries {
    fn from(wire: WireNovelSeries) -> NovelSeries {
        NovelSeries {
            id: wire.id,
            title: wire.title,
            caption: Rich::from_html(&wire.caption),
            count: wire.content_count,
            characters: wire.total_character_count,
            concluded: wire.is_concluded,
            user: User::from(wire.user),
        }
    }
}
