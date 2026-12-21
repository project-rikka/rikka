use serde::Deserialize;

use super::nullable;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Visibility {
    #[default]
    Public,
    Private,
}

impl Visibility {
    pub const ALL: [Visibility; 2] = [Visibility::Public, Visibility::Private];

    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Visibility::Public => "public",
            Visibility::Private => "private",
        }
    }

    #[must_use]
    pub fn from_code(code: &str) -> Visibility {
        match code {
            "private" => Visibility::Private,
            _ => Visibility::Public,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BookmarkTagState {
    pub name: String,
    pub registered: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BookmarkDetail {
    pub bookmarked: bool,
    pub visibility: Visibility,
    pub tags: Vec<BookmarkTagState>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct BookmarkTag {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Default, Deserialize)]
struct WireTagState {
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    is_registered: bool,
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireBookmarkDetail {
    #[serde(default, deserialize_with = "nullable")]
    is_bookmarked: bool,
    #[serde(default, deserialize_with = "nullable")]
    restrict: String,
    #[serde(default, deserialize_with = "nullable")]
    tags: Vec<WireTagState>,
}

impl From<WireBookmarkDetail> for BookmarkDetail {
    fn from(wire: WireBookmarkDetail) -> BookmarkDetail {
        BookmarkDetail {
            bookmarked: wire.is_bookmarked,
            visibility: Visibility::from_code(&wire.restrict),
            tags: wire
                .tags
                .into_iter()
                .filter(|tag| !tag.name.is_empty())
                .map(|tag| BookmarkTagState {
                    name: tag.name,
                    registered: tag.is_registered,
                })
                .collect(),
        }
    }
}

#[derive(Debug, Default, Deserialize)]
pub(crate) struct WireBookmarkTag {
    #[serde(default, deserialize_with = "nullable")]
    name: String,
    #[serde(default, deserialize_with = "nullable")]
    count: u32,
}

impl From<WireBookmarkTag> for BookmarkTag {
    fn from(wire: WireBookmarkTag) -> BookmarkTag {
        BookmarkTag {
            name: wire.name,
            count: wire.count,
        }
    }
}

pub(super) fn set_bookmarked(bookmarked: &mut bool, bookmarks: &mut u64, now: bool) {
    if *bookmarked == now {
        return;
    }
    *bookmarks = match now {
        true => *bookmarks + 1,
        false => bookmarks.saturating_sub(1),
    };
    *bookmarked = now;
}
