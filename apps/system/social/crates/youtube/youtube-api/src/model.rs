use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use rikka_innertube::PageId;
use serde::{Deserialize, Serialize};

use crate::rich::Rich;

macro_rules! identifier {
    ($name:ident) => {
        #[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            #[must_use]
            pub fn new(id: impl Into<String>) -> $name {
                $name(id.into())
            }

            #[must_use]
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

identifier!(VideoId);
identifier!(ChannelId);
identifier!(PlaylistId);

impl VideoId {
    #[must_use]
    pub fn watch_url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.0)
    }

    #[must_use]
    pub fn short_url(&self) -> String {
        format!("https://www.youtube.com/shorts/{}", self.0)
    }

    #[must_use]
    pub fn thumbnails(&self) -> Thumbnails {
        Thumbnails::from(vec![
            Thumbnail {
                url: format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", self.0),
                width: 320,
                height: 180,
            },
            Thumbnail {
                url: format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", self.0),
                width: 480,
                height: 360,
            },
        ])
    }

    #[must_use]
    pub fn portrait(&self) -> Thumbnails {
        Thumbnails::from(vec![Thumbnail {
            url: format!("https://i.ytimg.com/vi/{}/oar2.jpg", self.0),
            width: 1080,
            height: 1920,
        }])
    }
}

impl ChannelId {
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/channel/{}", self.0)
    }
}

impl PlaylistId {
    #[must_use]
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/playlist?list={}", self.0)
    }

    #[must_use]
    pub fn browse_id(&self) -> String {
        format!("VL{}", self.0)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Thumbnail {
    pub url: String,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Thumbnails(Arc<[Thumbnail]>);

impl Thumbnails {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[must_use]
    pub fn fitting(&self, width: u32) -> Option<&str> {
        self.0
            .iter()
            .filter(|thumbnail| thumbnail.width >= width)
            .min_by_key(|thumbnail| thumbnail.width)
            .or_else(|| self.0.iter().max_by_key(|thumbnail| thumbnail.width))
            .map(|thumbnail| absolute(&thumbnail.url))
    }

    #[must_use]
    pub fn largest(&self) -> Option<&str> {
        self.fitting(u32::MAX)
    }
}

fn absolute(url: &str) -> &str {
    url
}

impl From<Vec<Thumbnail>> for Thumbnails {
    fn from(thumbnails: Vec<Thumbnail>) -> Thumbnails {
        Thumbnails(Arc::from(thumbnails))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Form {
    #[default]
    Regular,
    Short,
    Live,
    Upcoming,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChannelRef {
    pub id: Option<ChannelId>,
    pub name: String,
    pub avatar: Thumbnails,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Video {
    pub id: VideoId,
    pub title: String,
    pub channel: Option<ChannelRef>,
    pub thumbnails: Thumbnails,
    pub length: Option<Duration>,
    pub views: Option<String>,
    pub published: Option<String>,
    pub form: Form,
    pub members_only: bool,
    pub snippet: Option<String>,
    pub watched: Option<u8>,
}

impl Video {
    #[must_use]
    pub fn bare(id: VideoId, form: Form) -> Video {
        let thumbnails = match form {
            Form::Short => id.portrait(),
            Form::Regular | Form::Live | Form::Upcoming => id.thumbnails(),
        };
        Video {
            thumbnails,
            id,
            title: String::new(),
            channel: None,
            length: None,
            views: None,
            published: None,
            form,
            members_only: false,
            snippet: None,
            watched: None,
        }
    }

    #[must_use]
    pub fn is_short(&self) -> bool {
        self.form == Form::Short
    }

    #[must_use]
    pub fn is_live(&self) -> bool {
        self.form == Form::Live
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ChannelCard {
    pub id: ChannelId,
    pub name: String,
    pub handle: Option<String>,
    pub avatar: Thumbnails,
    pub subscribers: Option<String>,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PlaylistCard {
    pub id: PlaylistId,
    pub title: String,
    pub thumbnails: Thumbnails,
    pub channel: Option<ChannelRef>,
    pub count: Option<String>,
    pub first: Option<VideoId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Item {
    Video(Video),
    Channel(ChannelCard),
    Playlist(PlaylistCard),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shelf {
    pub title: String,
    pub items: Vec<Item>,
}

impl Shelf {
    #[must_use]
    pub fn is_shorts(&self) -> bool {
        !self.items.is_empty()
            && self
                .items
                .iter()
                .all(|item| matches!(item, Item::Video(video) if video.is_short()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Entry {
    Item(Item),
    Shelf(Shelf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Endpoint {
    Browse,
    Search,
    Next,
}

impl Endpoint {
    #[must_use]
    pub fn path(self) -> &'static str {
        match self {
            Endpoint::Browse => "browse",
            Endpoint::Search => "search",
            Endpoint::Next => "next",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Continuation {
    pub endpoint: Endpoint,
    pub token: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Page {
    pub entries: Vec<Entry>,
    pub continuation: Option<Continuation>,
}

impl Page {
    pub fn videos(&self) -> impl Iterator<Item = &Video> {
        self.entries.iter().flat_map(|entry| {
            let items: Box<dyn Iterator<Item = &Item>> = match entry {
                Entry::Item(item) => Box::new(std::iter::once(item)),
                Entry::Shelf(shelf) => Box::new(shelf.items.iter()),
            };
            items.filter_map(|item| match item {
                Item::Video(video) => Some(video),
                Item::Channel(_) | Item::Playlist(_) => None,
            })
        })
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Chapter {
    pub title: String,
    pub start: Duration,
    pub thumbnails: Thumbnails,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Rating {
    Like,
    Dislike,
    #[default]
    Indifferent,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Owner {
    pub channel: ChannelRef,
    pub subscribers: Option<String>,
    pub subscribed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Watch {
    pub id: VideoId,
    pub title: String,
    pub views: Option<String>,
    pub short_views: Option<String>,
    pub date: Option<String>,
    pub relative_date: Option<String>,
    pub likes: Option<String>,
    pub rating: Rating,
    pub owner: Option<Owner>,
    pub description: Rich,
    pub chapters: Vec<Chapter>,
    pub comments: Option<Continuation>,
    pub comment_count: Option<String>,
    pub related: Page,
    pub queue: Option<Queue>,
    pub live: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Queue {
    pub id: PlaylistId,
    pub title: String,
    pub videos: Vec<Video>,
    pub current: Option<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Comment {
    pub id: String,
    pub author: String,
    pub author_channel: Option<ChannelId>,
    pub avatar: Thumbnails,
    pub text: Rich,
    pub published: String,
    pub likes: Option<String>,
    pub replies: Option<String>,
    pub hearted: bool,
    pub pinned: bool,
    pub creator: bool,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Thread {
    pub comment: Comment,
    pub replies: Option<Continuation>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Sorting {
    pub title: String,
    pub continuation: Continuation,
    pub selected: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Comments {
    pub count: Option<String>,
    pub sortings: Vec<Sorting>,
    pub threads: Vec<Thread>,
    pub continuation: Option<Continuation>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TabKind {
    Home,
    Videos,
    Shorts,
    Live,
    Releases,
    Playlists,
    Posts,
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChannelTab {
    pub kind: TabKind,
    pub title: String,
    pub params: String,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChannelHeader {
    pub id: ChannelId,
    pub name: String,
    pub handle: Option<String>,
    pub avatar: Thumbnails,
    pub banner: Thumbnails,
    pub subscribers: Option<String>,
    pub videos: Option<String>,
    pub description: Option<String>,
    pub subscribed: Option<bool>,
    pub verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChannelPage {
    pub header: ChannelHeader,
    pub tabs: Vec<ChannelTab>,
    pub content: Page,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PlaylistPage {
    pub id: PlaylistId,
    pub title: String,
    pub owner: Option<ChannelRef>,
    pub details: Vec<String>,
    pub description: Option<String>,
    pub thumbnails: Thumbnails,
    pub videos: Page,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilterOption {
    pub label: String,
    pub params: Option<String>,
    pub selected: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FilterGroup {
    pub title: String,
    pub options: Vec<FilterOption>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Results {
    pub page: Page,
    pub filters: Vec<FilterGroup>,
    pub corrected: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ShortsSequence {
    pub videos: Vec<VideoId>,
    pub continuation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Account {
    pub name: String,
    pub handle: Option<String>,
    pub avatar: Thumbnails,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OwnedChannel {
    pub name: String,
    pub handle: Option<String>,
    pub byline: Option<String>,
    pub avatar: Thumbnails,
    pub page: Option<PageId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Roster {
    pub channels: Vec<OwnedChannel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Subscription {
    pub channel: ChannelRef,
    pub fresh: bool,
}
