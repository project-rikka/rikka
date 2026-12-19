use fanbox_api::{Address, PostId};
use fanbox_client::Feed;
use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CreatorTab {
    Posts,
    Plans,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Route {
    Home,
    Supporting,
    Creators,
    Discover(Option<String>),
    Notifications,
    Creator { id: String, tab: CreatorTab },
    Post { creator: Option<String>, id: PostId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Destination {
    Home,
    Supporting,
    Creators,
    Discover,
    Notifications,
}

impl Destination {
    pub(crate) const ALL: [Destination; 5] = [
        Destination::Home,
        Destination::Supporting,
        Destination::Creators,
        Destination::Discover,
        Destination::Notifications,
    ];

    pub(crate) fn symbol(self) -> MaterialSymbol {
        match self {
            Destination::Home => MaterialSymbol::HOME,
            Destination::Supporting => MaterialSymbol::VOLUNTEER_ACTIVISM,
            Destination::Creators => MaterialSymbol::GROUP,
            Destination::Discover => MaterialSymbol::SEARCH,
            Destination::Notifications => MaterialSymbol::NOTIFICATIONS,
        }
    }

    pub(crate) fn label(self) -> Label {
        match self {
            Destination::Home => tr!("fanbox.nav.home"),
            Destination::Supporting => tr!("fanbox.nav.supporting"),
            Destination::Creators => tr!("fanbox.nav.creators"),
            Destination::Discover => tr!("fanbox.nav.discover"),
            Destination::Notifications => tr!("fanbox.nav.notifications"),
        }
    }

    pub(crate) fn route(self) -> Route {
        match self {
            Destination::Home => Route::Home,
            Destination::Supporting => Route::Supporting,
            Destination::Creators => Route::Creators,
            Destination::Discover => Route::Discover(None),
            Destination::Notifications => Route::Notifications,
        }
    }
}

impl Route {
    pub(crate) fn destination(&self) -> Option<Destination> {
        match self {
            Route::Home => Some(Destination::Home),
            Route::Supporting => Some(Destination::Supporting),
            Route::Creators => Some(Destination::Creators),
            Route::Discover(_) => Some(Destination::Discover),
            Route::Notifications => Some(Destination::Notifications),
            Route::Creator { .. } | Route::Post { .. } => None,
        }
    }

    pub(crate) fn feed(&self) -> Option<Feed> {
        match self {
            Route::Home => Some(Feed::Home),
            Route::Supporting => Some(Feed::Supporting),
            Route::Creator {
                id,
                tab: CreatorTab::Posts,
            } => Some(Feed::Creator(id.clone())),
            _ => None,
        }
    }

    pub(crate) fn address(&self) -> Address {
        match self {
            Route::Home => Address::Home,
            Route::Supporting => Address::Supporting,
            Route::Creators => Address::Creators,
            Route::Discover(None) => Address::Discover,
            Route::Discover(Some(query)) => Address::Search(query.clone()),
            Route::Notifications => Address::Notifications,
            Route::Creator {
                id,
                tab: CreatorTab::Posts,
            } => Address::Creator(id.clone()),
            Route::Creator {
                id,
                tab: CreatorTab::Plans,
            } => Address::Plans(id.clone()),
            Route::Post { creator, id } => Address::Post {
                creator: creator.clone(),
                id: id.clone(),
            },
        }
    }

    pub(crate) fn from_address(address: Address) -> Route {
        match address {
            Address::Home => Route::Home,
            Address::Supporting => Route::Supporting,
            Address::Creators => Route::Creators,
            Address::Discover => Route::Discover(None),
            Address::Search(query) => Route::Discover(Some(query)),
            Address::Notifications => Route::Notifications,
            Address::Creator(id) => Route::Creator {
                id,
                tab: CreatorTab::Posts,
            },
            Address::Plans(id) => Route::Creator {
                id,
                tab: CreatorTab::Plans,
            },
            Address::Post { creator, id } => Route::Post { creator, id },
        }
    }
}

impl social_surface::Route for Route {
    fn home() -> Route {
        Route::Home
    }

    fn same_page(&self, other: &Route) -> bool {
        match (self, other) {
            (Route::Discover(_), Route::Discover(_)) => true,
            (Route::Creator { id: a, .. }, Route::Creator { id: b, .. }) => a == b,
            _ => self == other,
        }
    }
}
