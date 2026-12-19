use std::collections::HashMap;

use rikka_app::prelude::*;
use youtube_api::{
    ChannelHeader, ChannelId, ChannelPage, ChannelTab, Continuation, Entry, FilterGroup, Item,
    Page, PlaylistId, PlaylistPage, Video, VideoId, YouTube,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Topic {
    Music,
    Live,
    Gaming,
    News,
    Sports,
}

impl Topic {
    pub(crate) const ALL: [Topic; 5] = [
        Topic::Music,
        Topic::Live,
        Topic::Gaming,
        Topic::News,
        Topic::Sports,
    ];

    pub(crate) fn channel(self) -> ChannelId {
        ChannelId::new(match self {
            Topic::Music => "UC-9-kyTW8ZkZNDHQJ6FgpwQ",
            Topic::Live => "UC4R8DWoMoI7CAwX8_LjQHig",
            Topic::Gaming => "UCOpNcN46UbXVtpKMrmU4Abg",
            Topic::News => "UCYfdidRxbB8Qhf0Nx7ioOYw",
            Topic::Sports => "UCEgdi0XIXXZ-qJOFPf4JSKw",
        })
    }

    pub(crate) fn symbol(self) -> MaterialSymbol {
        match self {
            Topic::Music => MaterialSymbol::MUSIC_NOTE,
            Topic::Live => MaterialSymbol::LIVE_TV,
            Topic::Gaming => MaterialSymbol::SPORTS_ESPORTS,
            Topic::News => MaterialSymbol::NEWSPAPER,
            Topic::Sports => MaterialSymbol::EMOJI_EVENTS,
        }
    }

    pub(crate) fn label(self) -> Label {
        match self {
            Topic::Music => tr!("youtube.explore.music"),
            Topic::Live => tr!("youtube.explore.live"),
            Topic::Gaming => tr!("youtube.explore.gaming"),
            Topic::News => tr!("youtube.explore.news"),
            Topic::Sports => tr!("youtube.explore.sports"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum FeedKey {
    Home,
    ForYou,
    Explore(Topic),
    Subscriptions,
    History,
    Playlists,
    Search {
        query: String,
        filter: Option<String>,
    },
    Channel {
        id: ChannelId,
        tab: Option<String>,
    },
    Playlist(PlaylistId),
    Related(VideoId),
}

#[derive(Clone, Debug, Default)]
pub(crate) enum Head {
    #[default]
    Plain,
    Results {
        filters: Vec<FilterGroup>,
        corrected: Option<String>,
    },
    Channel {
        header: ChannelHeader,
        tabs: Vec<ChannelTab>,
    },
    Playlist(Box<PlaylistPage>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    First,
    Idle,
    More,
    Failed(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Listing {
    pub(crate) head: Head,
    pub(crate) entries: Vec<Entry>,
    pub(crate) continuation: Option<Continuation>,
    pub(crate) status: Status,
}

impl Listing {
    fn loading() -> Listing {
        Listing {
            head: Head::Plain,
            entries: Vec::new(),
            continuation: None,
            status: Status::First,
        }
    }

    pub(crate) fn items(&self) -> Vec<&Item> {
        self.entries
            .iter()
            .flat_map(|entry| -> Box<dyn Iterator<Item = &Item>> {
                match entry {
                    Entry::Item(item) => Box::new(std::iter::once(item)),
                    Entry::Shelf(shelf) => Box::new(shelf.items.iter()),
                }
            })
            .collect()
    }

    pub(crate) fn can_grow(&self) -> bool {
        self.continuation.is_some() && self.status == Status::Idle
    }
}

pub(crate) enum Loaded {
    Page(Box<Head>, Page),
    Related(Vec<Vec<Video>>),
}

#[derive(Debug, Default)]
pub(crate) struct Feeds {
    listings: HashMap<FeedKey, Listing>,
}

impl Feeds {
    pub(crate) fn get(&self, key: &FeedKey) -> Option<&Listing> {
        self.listings.get(key)
    }

    pub(crate) fn begin(&mut self, key: &FeedKey) -> bool {
        match self.listings.get(key) {
            Some(listing) if !matches!(listing.status, Status::Failed(_)) => false,
            _ => {
                self.listings.insert(key.clone(), Listing::loading());
                true
            }
        }
    }

    pub(crate) fn forget(&mut self, key: &FeedKey) {
        self.listings.remove(key);
    }

    pub(crate) fn keep(&mut self, mut wanted: impl FnMut(&FeedKey) -> bool) {
        self.listings.retain(|key, _| wanted(key));
    }

    pub(crate) fn forget_signed(&mut self) {
        self.listings.retain(|key, _| {
            !matches!(
                key,
                FeedKey::Home | FeedKey::Subscriptions | FeedKey::History | FeedKey::Playlists
            )
        });
    }

    pub(crate) fn grow(&mut self, key: &FeedKey) -> Option<Continuation> {
        let listing = self.listings.get_mut(key)?;
        if !listing.can_grow() {
            return None;
        }
        listing.status = Status::More;
        listing.continuation.clone()
    }

    pub(crate) fn landed(&mut self, key: &FeedKey, head: Head, page: Page) {
        self.listings.insert(
            key.clone(),
            Listing {
                head,
                entries: page.entries,
                continuation: page.continuation,
                status: Status::Idle,
            },
        );
    }

    pub(crate) fn grew(&mut self, key: &FeedKey, page: Page) {
        if let Some(listing) = self.listings.get_mut(key) {
            listing.entries.extend(page.entries);
            listing.continuation = page.continuation;
            listing.status = Status::Idle;
        }
    }

    pub(crate) fn failed(&mut self, key: &FeedKey, reason: String) {
        if let Some(listing) = self.listings.get_mut(key) {
            match listing.status {
                Status::More => listing.status = Status::Idle,
                _ => listing.status = Status::Failed(reason),
            }
        }
    }
}

pub(crate) async fn load(
    youtube: YouTube,
    key: FeedKey,
    seeds: Vec<VideoId>,
) -> youtube_api::Result<Loaded> {
    let plain = |page: Page| Loaded::Page(Box::new(Head::Plain), page);
    Ok(match key {
        FeedKey::Home => plain(youtube.home().await?),
        FeedKey::ForYou => {
            let related = seeds.iter().map(|seed| {
                let youtube = youtube.clone();
                async move { youtube.watch(seed, None).await }
            });
            let lists = futures_util::future::join_all(related)
                .await
                .into_iter()
                .filter_map(|watched| {
                    watched
                        .inspect_err(|error| {
                            tracing::warn!("failed to load related videos: {error}")
                        })
                        .ok()
                })
                .map(|watch| watch.related.videos().cloned().collect())
                .collect();
            Loaded::Related(lists)
        }
        FeedKey::Explore(topic) => {
            let page = youtube.channel(&topic.channel(), None).await?;
            plain(page.content)
        }
        FeedKey::Subscriptions => plain(youtube.browse("FEsubscriptions", None).await?),
        FeedKey::History => plain(youtube.browse("FEhistory", None).await?),
        FeedKey::Playlists => plain(youtube.browse("FEplaylist_aggregation", None).await?),
        FeedKey::Search { query, filter } => {
            let results = youtube.search(&query, filter.as_deref()).await?;
            Loaded::Page(
                Box::new(Head::Results {
                    filters: results.filters,
                    corrected: results.corrected,
                }),
                results.page,
            )
        }
        FeedKey::Channel { id, tab } => {
            let ChannelPage {
                header,
                tabs,
                content,
            } = youtube.channel(&id, tab.as_deref()).await?;
            Loaded::Page(Box::new(Head::Channel { header, tabs }), content)
        }
        FeedKey::Playlist(id) => {
            let mut page = youtube.playlist(&id).await?;
            let videos = std::mem::take(&mut page.videos);
            Loaded::Page(Box::new(Head::Playlist(Box::new(page))), videos)
        }
        FeedKey::Related(id) => plain(youtube.watch(&id, None).await?.related),
    })
}
