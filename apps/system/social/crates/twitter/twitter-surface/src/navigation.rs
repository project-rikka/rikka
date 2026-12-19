use rikka_app::prelude::*;
use twitter_client::{Address, Engagers, Feed, People, ProfileTab, SearchTab};
use twitter_core::{ListId, NotificationTab, TweetId};

use crate::feeds::FeedKey;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Route {
    Home(Feed),
    Explore,
    Search { query: String, tab: SearchTab },
    Notifications(NotificationTab),
    Messages,
    Bookmarks,
    Lists,
    List(ListId),
    ListMembers(ListId),
    UserLists(String),
    Profile { handle: String, tab: ProfileTab },
    People { handle: String, kind: People },
    Tweet(TweetId),
    Engagers { tweet: TweetId, kind: Engagers },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Destination {
    Home,
    Explore,
    Notifications,
    Messages,
    Bookmarks,
    Lists,
    Profile,
}

impl Destination {
    pub(crate) const ALL: [Destination; 7] = [
        Destination::Home,
        Destination::Explore,
        Destination::Notifications,
        Destination::Messages,
        Destination::Bookmarks,
        Destination::Lists,
        Destination::Profile,
    ];
}

impl Route {
    pub(crate) fn destination(&self) -> Option<Destination> {
        match self {
            Route::Home(_) => Some(Destination::Home),
            Route::Explore | Route::Search { .. } => Some(Destination::Explore),
            Route::Notifications(_) => Some(Destination::Notifications),
            Route::Messages => Some(Destination::Messages),
            Route::Bookmarks => Some(Destination::Bookmarks),
            Route::Lists | Route::List(_) | Route::ListMembers(_) => Some(Destination::Lists),
            Route::Profile { .. }
            | Route::People { .. }
            | Route::UserLists(_)
            | Route::Tweet(_)
            | Route::Engagers { .. } => None,
        }
    }

    pub(crate) fn tab(&self) -> usize {
        match self {
            Route::Home(feed) => *feed as usize,
            Route::Search { tab, .. } => SearchTab::ALL
                .iter()
                .position(|known| known == tab)
                .unwrap_or(0),
            Route::Notifications(tab) => NotificationTab::ALL
                .iter()
                .position(|known| known == tab)
                .unwrap_or(0),
            Route::Profile { tab, .. } => *tab as usize,
            Route::People { kind, .. } => *kind as usize,
            Route::Engagers { kind, .. } => *kind as usize,
            _ => 0,
        }
    }

    pub(crate) fn feed(&self, profile: Option<twitter_core::UserId>) -> Option<FeedKey> {
        Some(match self {
            Route::Home(feed) => FeedKey::Home(*feed),
            Route::Explore => FeedKey::Trends,
            Route::Search { query, tab } => FeedKey::Search {
                query: query.clone(),
                tab: *tab,
            },
            Route::Notifications(tab) => FeedKey::Notifications(*tab),
            Route::Messages => return None,
            Route::Bookmarks => FeedKey::Bookmarks,
            Route::Lists => FeedKey::OwnLists,
            Route::List(list) => FeedKey::List(*list),
            Route::ListMembers(list) => FeedKey::ListMembers(*list),
            Route::UserLists(handle) => FeedKey::UserLists(handle.to_lowercase()),
            Route::Profile { handle, tab } => FeedKey::Profile {
                user: profile?,
                handle: handle.to_lowercase(),
                tab: *tab,
            },
            Route::People { handle, kind } => FeedKey::People {
                handle: handle.to_lowercase(),
                kind: *kind,
            },
            Route::Tweet(tweet) => FeedKey::Conversation(*tweet),
            Route::Engagers { tweet, kind } => FeedKey::Engagers {
                tweet: *tweet,
                kind: *kind,
            },
        })
    }

    pub(crate) fn url(&self, me: Option<&str>) -> String {
        match self {
            Route::Home(_) => Address::Home,
            Route::Explore => Address::Explore,
            Route::Search { query, .. } => Address::Search(query.clone()),
            Route::Notifications(_) => Address::Notifications,
            Route::Messages => Address::Messages,
            Route::Bookmarks => Address::Bookmarks,
            Route::Lists => match me {
                Some(handle) => Address::Lists(handle.to_owned()),
                None => Address::Home,
            },
            Route::List(list) | Route::ListMembers(list) => Address::List(*list),
            Route::UserLists(handle) => Address::Lists(handle.clone()),
            Route::Profile { handle, .. } | Route::People { handle, .. } => {
                Address::Profile(handle.clone())
            }
            Route::Tweet(tweet) | Route::Engagers { tweet, .. } => Address::Status(*tweet),
        }
        .url()
    }

    fn same_page(&self, other: &Route) -> bool {
        match (self, other) {
            (Route::Home(_), Route::Home(_))
            | (Route::Notifications(_), Route::Notifications(_))
            | (Route::Explore, Route::Explore)
            | (Route::Messages, Route::Messages)
            | (Route::Bookmarks, Route::Bookmarks)
            | (Route::Lists, Route::Lists) => true,
            (Route::Search { query: a, .. }, Route::Search { query: b, .. }) => a == b,
            (Route::Profile { handle: a, .. }, Route::Profile { handle: b, .. })
            | (Route::People { handle: a, .. }, Route::People { handle: b, .. }) => {
                a.eq_ignore_ascii_case(b)
            }
            (Route::Engagers { tweet: a, .. }, Route::Engagers { tweet: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Link {
    Route(Route),
    Post(String),
    Chat(String),
}

impl Link {
    pub(crate) fn parse(text: &str) -> Option<Link> {
        let route = match Address::parse(text)? {
            Address::Home => Route::Home(Feed::ForYou),
            Address::Explore => Route::Explore,
            Address::Search(query) => Route::Search {
                query,
                tab: SearchTab::Top,
            },
            Address::Notifications => Route::Notifications(NotificationTab::All),
            Address::Messages => Route::Messages,
            Address::Chat(conversation) => return Some(Link::Chat(conversation)),
            Address::Bookmarks => Route::Bookmarks,
            Address::List(list) => Route::List(list),
            Address::Status(tweet) => Route::Tweet(tweet),
            Address::Profile(handle) => Route::Profile {
                handle,
                tab: ProfileTab::Posts,
            },
            Address::Lists(handle) => Route::UserLists(handle),
            Address::Post(text) => return Some(Link::Post(text)),
        };
        Some(Link::Route(route))
    }
}

#[derive(State)]
pub(crate) struct Navigation {
    stack: Tracked<Vec<Route>>,
}

impl Navigation {
    pub(crate) fn new() -> Navigation {
        Navigation {
            stack: Tracked::new(vec![Route::Home(Feed::ForYou)]),
        }
    }

    pub(crate) fn top(&self) -> &Route {
        self.stack.last().unwrap_or(&Route::Home(Feed::ForYou))
    }

    pub(crate) fn depth(&self) -> usize {
        self.stack.len()
    }

    pub(crate) fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    pub(crate) fn destination(&self) -> Option<Destination> {
        self.stack.first().and_then(Route::destination)
    }

    pub(crate) fn root(&mut self, route: Route) {
        self.stack.set(vec![route]);
    }

    pub(crate) fn push(&mut self, route: Route) {
        if self.top() == &route {
            return;
        }
        if self.top().same_page(&route) {
            self.retab(route);
            return;
        }
        self.stack.push(route);
    }

    pub(crate) fn retab(&mut self, route: Route) {
        if let Some(top) = self.stack.last_mut() {
            *top = route;
        }
    }

    pub(crate) fn back(&mut self) -> bool {
        if self.stack.len() <= 1 {
            return false;
        }
        self.stack.pop();
        true
    }
}

impl std::fmt::Debug for Navigation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Navigation")
            .field("stack", &*self.stack)
            .finish()
    }
}
