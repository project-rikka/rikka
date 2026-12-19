use bilibili_api::{
    Address, Bvid, FolderId, Mid, NoticeKind, RoomId, SearchKind, SearchOrder, Source, SpaceOrder,
    Zone,
};
use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum HomeTab {
    Recommended,
    Popular,
    Ranking(Zone),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LiveTab {
    Recommended,
    Following,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum UserTab {
    Videos(SpaceOrder),
    Dynamics,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Route {
    Home(HomeTab),
    Live(LiveTab),
    Dynamics,
    Messages,
    Chat(Mid),
    Notices(NoticeKind),
    History,
    WatchLater,
    Favorites(Option<FolderId>),
    Downloads,
    Search {
        query: String,
        kind: SearchKind,
        order: SearchOrder,
    },
    Video {
        bvid: Bvid,
        part: Option<u32>,
    },
    Room(RoomId),
    User {
        mid: Mid,
        tab: UserTab,
    },
    Dynamic(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Destination {
    Home,
    Live,
    Dynamics,
    Messages,
    Notices,
    History,
    WatchLater,
    Favorites,
    Downloads,
}

impl Destination {
    pub(crate) const ALL: [Destination; 9] = [
        Destination::Home,
        Destination::Live,
        Destination::Dynamics,
        Destination::Messages,
        Destination::Notices,
        Destination::History,
        Destination::WatchLater,
        Destination::Favorites,
        Destination::Downloads,
    ];

    pub(crate) fn symbol(self) -> MaterialSymbol {
        match self {
            Destination::Home => MaterialSymbol::HOME,
            Destination::Live => MaterialSymbol::LIVE_TV,
            Destination::Dynamics => MaterialSymbol::DYNAMIC_FEED,
            Destination::Messages => MaterialSymbol::CHAT,
            Destination::Notices => MaterialSymbol::NOTIFICATIONS,
            Destination::History => MaterialSymbol::HISTORY,
            Destination::WatchLater => MaterialSymbol::WATCH_LATER,
            Destination::Favorites => MaterialSymbol::STAR,
            Destination::Downloads => MaterialSymbol::DOWNLOAD,
        }
    }

    pub(crate) fn label(self) -> Label {
        match self {
            Destination::Home => tr!("bilibili.nav.home"),
            Destination::Live => tr!("bilibili.nav.live"),
            Destination::Dynamics => tr!("bilibili.nav.dynamics"),
            Destination::Messages => tr!("bilibili.nav.messages"),
            Destination::Notices => tr!("bilibili.nav.notices"),
            Destination::History => tr!("bilibili.nav.history"),
            Destination::WatchLater => tr!("bilibili.nav.watch-later"),
            Destination::Favorites => tr!("bilibili.nav.favorites"),
            Destination::Downloads => tr!("bilibili.nav.downloads"),
        }
    }

    pub(crate) fn route(self) -> Route {
        match self {
            Destination::Home => Route::Home(HomeTab::Recommended),
            Destination::Live => Route::Live(LiveTab::Recommended),
            Destination::Dynamics => Route::Dynamics,
            Destination::Messages => Route::Messages,
            Destination::Notices => Route::Notices(NoticeKind::Reply),
            Destination::History => Route::History,
            Destination::WatchLater => Route::WatchLater,
            Destination::Favorites => Route::Favorites(None),
            Destination::Downloads => Route::Downloads,
        }
    }

    pub(crate) fn needs_account(self) -> bool {
        !matches!(
            self,
            Destination::Home | Destination::Live | Destination::Downloads
        )
    }
}

impl Route {
    pub(crate) fn destination(&self) -> Option<Destination> {
        Some(match self {
            Route::Home(_) | Route::Search { .. } => Destination::Home,
            Route::Live(_) => Destination::Live,
            Route::Dynamics => Destination::Dynamics,
            Route::Messages | Route::Chat(_) => Destination::Messages,
            Route::Notices(_) => Destination::Notices,
            Route::History => Destination::History,
            Route::WatchLater => Destination::WatchLater,
            Route::Favorites(_) => Destination::Favorites,
            Route::Downloads => Destination::Downloads,
            Route::Video { .. } | Route::Room(_) | Route::User { .. } | Route::Dynamic(_) => {
                return None;
            }
        })
    }

    pub(crate) fn needs_account(&self) -> bool {
        self.destination().is_some_and(Destination::needs_account)
    }

    pub(crate) fn source(&self) -> Option<Source> {
        Some(match self {
            Route::Home(HomeTab::Recommended) => Source::Recommended,
            Route::Home(HomeTab::Popular) => Source::Popular,
            Route::Home(HomeTab::Ranking(zone)) => Source::Ranking(*zone),
            Route::Live(LiveTab::Recommended) => Source::LiveRecommended,
            Route::Live(LiveTab::Following) => Source::LiveFollowing,
            Route::Dynamics => Source::Dynamics,
            Route::History => Source::History,
            Route::WatchLater => Source::WatchLater,
            Route::Favorites(Some(folder)) => Source::Favorites(*folder),
            Route::Search { query, kind, order } => Source::Search {
                query: query.clone(),
                kind: *kind,
                order: *order,
            },
            Route::User {
                mid,
                tab: UserTab::Videos(order),
            } => Source::SpaceVideos {
                mid: *mid,
                order: *order,
            },
            Route::User {
                mid,
                tab: UserTab::Dynamics,
            } => Source::SpaceDynamics(*mid),
            Route::Video { bvid, .. } => Source::Related(bvid.clone()),
            Route::Favorites(None)
            | Route::Messages
            | Route::Chat(_)
            | Route::Notices(_)
            | Route::Downloads
            | Route::Room(_)
            | Route::Dynamic(_) => return None,
        })
    }

    pub(crate) fn address(&self) -> Address {
        match self {
            Route::Home(HomeTab::Recommended) | Route::Downloads => Address::Home,
            Route::Home(HomeTab::Popular) => Address::Popular,
            Route::Home(HomeTab::Ranking(_)) => Address::Ranking,
            Route::Live(_) => Address::Live,
            Route::Dynamics => Address::Dynamics,
            Route::Messages => Address::Messages,
            Route::Chat(mid) => Address::Chat(*mid),
            Route::Notices(_) => Address::Notifications,
            Route::History => Address::History,
            Route::WatchLater => Address::WatchLater,
            Route::Favorites(folder) => Address::Favorites(*folder),
            Route::Search { query, .. } => Address::Search(query.clone()),
            Route::Video { bvid, part } => Address::Video {
                bvid: bvid.clone(),
                part: *part,
                at: None,
            },
            Route::Room(room) => Address::Room(*room),
            Route::User { mid, .. } => Address::User(*mid),
            Route::Dynamic(id) => Address::Dynamic(id.clone()),
        }
    }

    pub(crate) fn from_address(address: Address) -> Option<Route> {
        Some(match address {
            Address::Home => Route::Home(HomeTab::Recommended),
            Address::Popular => Route::Home(HomeTab::Popular),
            Address::Ranking => Route::Home(HomeTab::Ranking(Zone::All)),
            Address::Live => Route::Live(LiveTab::Recommended),
            Address::Dynamics => Route::Dynamics,
            Address::Video { bvid, part, .. } => Route::Video { bvid, part },
            Address::User(mid) => Route::User {
                mid,
                tab: UserTab::Videos(SpaceOrder::Newest),
            },
            Address::Room(room) => Route::Room(room),
            Address::Dynamic(id) => Route::Dynamic(id),
            Address::Search(query) => Route::Search {
                query,
                kind: SearchKind::Videos,
                order: SearchOrder::Relevance,
            },
            Address::WatchLater => Route::WatchLater,
            Address::History => Route::History,
            Address::Favorites(folder) => Route::Favorites(folder),
            Address::Messages => Route::Messages,
            Address::Chat(mid) => Route::Chat(mid),
            Address::Notifications => Route::Notices(NoticeKind::Reply),
            Address::Short(_) => return None,
        })
    }
}

impl social_surface::Route for Route {
    fn home() -> Route {
        Route::Home(HomeTab::Recommended)
    }

    fn same_page(&self, other: &Route) -> bool {
        match (self, other) {
            (Route::Home(_), Route::Home(_))
            | (Route::Live(_), Route::Live(_))
            | (Route::Notices(_), Route::Notices(_))
            | (Route::Favorites(_), Route::Favorites(_)) => true,
            (Route::Search { query: a, .. }, Route::Search { query: b, .. }) => a == b,
            (Route::User { mid: a, .. }, Route::User { mid: b, .. }) => a == b,
            (Route::Video { bvid: a, .. }, Route::Video { bvid: b, .. }) => a == b,
            _ => self == other,
        }
    }
}
