mod bookmark;
mod comment;
mod illust;
mod notification;
mod novel;
mod series;
mod trend;
mod ugoira;
mod user;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer};

pub use bookmark::{BookmarkDetail, BookmarkTag, BookmarkTagState, Visibility};
pub use comment::{Comment, Stamp};
pub use illust::{Illust, IllustKind, Pictures};
pub use notification::Notification;
pub use novel::Novel;
pub use series::{IllustSeries, NovelSeries, SeriesRef};
pub use trend::TrendTag;
pub use ugoira::{Ugoira, UgoiraFrame, UgoiraQuality};
pub use user::{Profile, User, UserPreview};

pub(crate) use bookmark::{WireBookmarkDetail, WireBookmarkTag};
pub(crate) use comment::{WireComment, WireStamp};
pub(crate) use illust::WireIllust;
pub(crate) use notification::WireNotification;
pub(crate) use novel::WireNovel;
pub(crate) use series::{WireIllustSeries, WireNovelSeries};
pub(crate) use trend::WireTrendTag;
pub(crate) use ugoira::WireUgoira;
pub(crate) use user::{WireUser, WireUserDetail, WireUserPreview};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Rating {
    #[default]
    General,
    R18,
    R18G,
}

impl Rating {
    #[must_use]
    pub fn from_restrict(x_restrict: u8) -> Rating {
        match x_restrict {
            0 => Rating::General,
            1 => Rating::R18,
            _ => Rating::R18G,
        }
    }

    #[must_use]
    pub fn is_adult(self) -> bool {
        self != Rating::General
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AiType {
    #[default]
    Unstated,
    Human,
    Generated,
}

impl AiType {
    #[must_use]
    pub fn from_code(code: u8) -> AiType {
        match code {
            1 => AiType::Human,
            2 => AiType::Generated,
            _ => AiType::Unstated,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Tag {
    pub name: String,
    pub translated: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireTag {
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    translated_name: Option<String>,
}

impl From<WireTag> for Tag {
    fn from(wire: WireTag) -> Tag {
        Tag {
            name: wire.name,
            translated: wire.translated_name.filter(|text| !text.is_empty()),
        }
    }
}

pub(crate) fn nullable<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

pub(crate) fn timestamp(text: &str) -> Timestamp {
    text.parse().unwrap_or(Timestamp::UNIX_EPOCH)
}

pub(crate) fn tags(wire: Vec<WireTag>) -> Vec<Tag> {
    wire.into_iter()
        .filter(|tag| !tag.name.is_empty())
        .map(Tag::from)
        .collect()
}
