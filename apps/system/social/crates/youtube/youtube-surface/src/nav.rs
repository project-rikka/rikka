use youtube_api::{ChannelId, PlaylistId, VideoId};

use crate::feeds::Topic;

const ORIGIN: &str = "https://www.youtube.com/";
const HOST: &str = "youtube.com";

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Place {
    Home,
    Explore(Topic),
    Shorts,
    Subscriptions,
    History,
    Playlists,
    Downloads,
    Settings,
    Search {
        query: String,
        filter: Option<String>,
    },
    Watch {
        video: VideoId,
        playlist: Option<PlaylistId>,
    },
    Channel {
        id: ChannelId,
        tab: Option<String>,
    },
    Playlist(PlaylistId),
}

impl Place {
    pub(crate) fn root(&self) -> usize {
        match self {
            Place::Home => 0,
            Place::Explore(topic) => 1 + *topic as usize,
            Place::Shorts => 10,
            Place::Subscriptions => 11,
            Place::History => 12,
            Place::Playlists => 13,
            Place::Downloads => 14,
            Place::Settings => 15,
            Place::Search { .. } => 16,
            Place::Watch { .. } | Place::Channel { .. } | Place::Playlist(_) => 17,
        }
    }

    pub(crate) fn is_watch(&self) -> bool {
        matches!(self, Place::Watch { .. })
    }

    pub(crate) fn url(&self) -> String {
        let mut url = rikka_net::Url::parse(ORIGIN).expect("the YouTube address parses");
        match self {
            Place::Home | Place::Downloads | Place::Settings => {}
            Place::Explore(topic) => url.set_path(&format!("channel/{}", topic.channel().as_str())),
            Place::Shorts => url.set_path("shorts"),
            Place::Subscriptions => url.set_path("feed/subscriptions"),
            Place::History => url.set_path("feed/history"),
            Place::Playlists => url.set_path("feed/playlists"),
            Place::Search { query, .. } => {
                url.set_path("results");
                url.query_pairs_mut().append_pair("search_query", query);
            }
            Place::Watch { video, playlist } => {
                url.set_path("watch");
                url.query_pairs_mut().append_pair("v", video.as_str());
                if let Some(playlist) = playlist {
                    url.query_pairs_mut().append_pair("list", playlist.as_str());
                }
            }
            Place::Channel { id, .. } => url.set_path(&format!("channel/{}", id.as_str())),
            Place::Playlist(id) => {
                url.set_path("playlist");
                url.query_pairs_mut().append_pair("list", id.as_str());
            }
        }
        url.to_string()
    }

    pub(crate) fn from_url(text: &str) -> Option<Place> {
        let url = rikka_net::Url::parse(text.trim()).ok()?;
        let host = url
            .host_str()?
            .trim_start_matches("www.")
            .trim_start_matches("m.");
        if host != HOST {
            return None;
        }
        let path: Vec<&str> = url
            .path_segments()?
            .filter(|segment| !segment.is_empty())
            .collect();
        match path.as_slice() {
            [] => Some(Place::Home),
            ["shorts"] => Some(Place::Shorts),
            ["feed", "subscriptions"] => Some(Place::Subscriptions),
            ["feed", "history"] => Some(Place::History),
            ["feed", "playlists"] => Some(Place::Playlists),
            ["channel", id] => Topic::ALL
                .into_iter()
                .find(|topic| topic.channel().as_str() == *id)
                .map(Place::Explore),
            _ => None,
        }
    }
}

#[derive(Debug)]
pub(crate) struct Nav {
    trail: Vec<Place>,
    ahead: Vec<Place>,
}

impl Nav {
    pub(crate) fn new() -> Nav {
        Nav {
            trail: vec![Place::Home],
            ahead: Vec::new(),
        }
    }

    pub(crate) fn current(&self) -> &Place {
        self.trail.last().unwrap_or(&Place::Home)
    }

    pub(crate) fn origin(&self) -> &Place {
        self.trail.first().unwrap_or(&Place::Home)
    }

    pub(crate) fn position(&self) -> (usize, usize) {
        (self.origin().root(), self.trail.len())
    }

    pub(crate) fn places(&self) -> impl Iterator<Item = &Place> {
        self.trail.iter().chain(&self.ahead)
    }

    pub(crate) fn can_go_back(&self) -> bool {
        self.trail.len() > 1
    }

    pub(crate) fn go(&mut self, place: Place) {
        if self.current() == &place {
            return;
        }
        if let (Some(Place::Watch { .. }), Place::Watch { .. }) = (self.trail.last(), &place) {
            self.trail.pop();
        }
        self.trail.push(place);
        self.ahead.clear();
    }

    pub(crate) fn root(&mut self, place: Place) {
        self.trail = vec![place];
        self.ahead.clear();
    }

    pub(crate) fn back(&mut self) {
        if self.trail.len() > 1
            && let Some(left) = self.trail.pop()
        {
            self.ahead.push(left);
        }
    }

    pub(crate) fn forward(&mut self) {
        if let Some(place) = self.ahead.pop() {
            self.trail.push(place);
        }
    }
}
