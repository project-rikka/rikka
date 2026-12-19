use jiff::civil::Date;
use pixiv_api::{
    Address, Chart, IllustId, NovelId, Search, SeriesId, Source, UserId, Visibility, Work,
};
use rikka_app::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum UserTab {
    Illusts,
    Manga,
    Novels,
    Bookmarks,
    Following,
}

impl UserTab {
    pub(crate) const ALL: [UserTab; 5] = [
        UserTab::Illusts,
        UserTab::Manga,
        UserTab::Novels,
        UserTab::Bookmarks,
        UserTab::Following,
    ];
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Route {
    Home(Work),
    Following {
        work: Work,
        visibility: Option<Visibility>,
    },
    Ranking {
        work: Work,
        chart: Chart,
        date: Option<Date>,
    },
    Discover(Work),
    Search(Search),
    People(String),
    Bookmarks {
        work: Work,
        visibility: Visibility,
        tag: Option<String>,
    },
    Notifications,
    Illust(IllustId),
    Novel(NovelId),
    IllustSeries {
        user: UserId,
        series: SeriesId,
    },
    NovelSeries(SeriesId),
    User {
        user: UserId,
        tab: UserTab,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Destination {
    Home,
    Following,
    Ranking,
    Discover,
    Bookmarks,
    Notifications,
    Profile,
}

impl Destination {
    pub(crate) const ALL: [Destination; 7] = [
        Destination::Home,
        Destination::Following,
        Destination::Ranking,
        Destination::Discover,
        Destination::Bookmarks,
        Destination::Notifications,
        Destination::Profile,
    ];

    pub(crate) fn symbol(self) -> MaterialSymbol {
        match self {
            Destination::Home => MaterialSymbol::HOME,
            Destination::Following => MaterialSymbol::GROUP,
            Destination::Ranking => MaterialSymbol::EMOJI_EVENTS,
            Destination::Discover => MaterialSymbol::SEARCH,
            Destination::Bookmarks => MaterialSymbol::FAVORITE,
            Destination::Notifications => MaterialSymbol::NOTIFICATIONS,
            Destination::Profile => MaterialSymbol::PERSON,
        }
    }

    pub(crate) fn label(self) -> Label {
        match self {
            Destination::Home => tr!("pixiv.nav.home"),
            Destination::Following => tr!("pixiv.nav.following"),
            Destination::Ranking => tr!("pixiv.nav.ranking"),
            Destination::Discover => tr!("pixiv.nav.discover"),
            Destination::Bookmarks => tr!("pixiv.nav.bookmarks"),
            Destination::Notifications => tr!("pixiv.nav.notifications"),
            Destination::Profile => tr!("pixiv.nav.profile"),
        }
    }

    pub(crate) fn route(self, work: Work, me: Option<UserId>) -> Option<Route> {
        Some(match self {
            Destination::Home => Route::Home(work),
            Destination::Following => Route::Following {
                work,
                visibility: None,
            },
            Destination::Ranking => Route::Ranking {
                work,
                chart: Chart::Daily,
                date: None,
            },
            Destination::Discover => Route::Discover(work),
            Destination::Bookmarks => Route::Bookmarks {
                work,
                visibility: Visibility::Public,
                tag: None,
            },
            Destination::Notifications => Route::Notifications,
            Destination::Profile => Route::User {
                user: me?,
                tab: UserTab::Illusts,
            },
        })
    }
}

impl Route {
    pub(crate) fn destination(&self, me: Option<UserId>) -> Option<Destination> {
        match self {
            Route::Home(_) => Some(Destination::Home),
            Route::Following { .. } => Some(Destination::Following),
            Route::Ranking { .. } => Some(Destination::Ranking),
            Route::Discover(_) | Route::Search(_) | Route::People(_) => Some(Destination::Discover),
            Route::Bookmarks { .. } => Some(Destination::Bookmarks),
            Route::Notifications => Some(Destination::Notifications),
            Route::User { user, .. } if Some(*user) == me => Some(Destination::Profile),
            _ => None,
        }
    }

    pub(crate) fn work(&self) -> Option<Work> {
        match self {
            Route::Home(work) | Route::Discover(work) => Some(*work),
            Route::Following { work, .. }
            | Route::Ranking { work, .. }
            | Route::Bookmarks { work, .. } => Some(*work),
            Route::Search(search) => Some(search.work),
            _ => None,
        }
    }

    pub(crate) fn source(&self, me: UserId) -> Option<Source> {
        Some(match self {
            Route::Home(work) => Source::Recommended(*work),
            Route::Following { work, visibility } => Source::Following {
                work: *work,
                visibility: *visibility,
            },
            Route::Ranking { work, chart, date } => Source::Ranking {
                work: *work,
                chart: *chart,
                date: *date,
            },
            Route::Search(search) => Source::Search(search.clone()),
            Route::People(word) => Source::People(word.clone()),
            Route::Bookmarks {
                work,
                visibility,
                tag,
            } => Source::Bookmarks {
                user: me,
                work: *work,
                visibility: *visibility,
                tag: tag.clone(),
            },
            Route::IllustSeries { series, .. } => Source::IllustSeries(*series),
            Route::NovelSeries(series) => Source::NovelSeries(*series),
            Route::User { user, tab } => match tab {
                UserTab::Illusts => Source::UserWorks {
                    user: *user,
                    work: Work::Illust,
                },
                UserTab::Manga => Source::UserWorks {
                    user: *user,
                    work: Work::Manga,
                },
                UserTab::Novels => Source::UserWorks {
                    user: *user,
                    work: Work::Novel,
                },
                UserTab::Bookmarks => Source::Bookmarks {
                    user: *user,
                    work: Work::Illust,
                    visibility: Visibility::Public,
                    tag: None,
                },
                UserTab::Following => Source::Followed {
                    user: *user,
                    visibility: Visibility::Public,
                },
            },
            Route::Illust(illust) => Source::Related(*illust),
            Route::Discover(_) | Route::Notifications | Route::Novel(_) => return None,
        })
    }

    pub(crate) fn address(&self, me: Option<UserId>) -> Address {
        match self {
            Route::Home(work) | Route::Discover(work) => Address::Home(*work),
            Route::Following { work, .. } => Address::Following(*work),
            Route::Ranking { work, chart, .. } => Address::Ranking {
                work: *work,
                chart: *chart,
            },
            Route::Search(search) => Address::Search {
                word: search.word.clone(),
                work: search.work,
            },
            Route::People(word) => Address::Search {
                word: word.clone(),
                work: Work::Illust,
            },
            Route::Bookmarks { work, .. } => match me {
                Some(user) => Address::UserBookmarks { user, work: *work },
                None => Address::Home(*work),
            },
            Route::Notifications => Address::Notifications,
            Route::Illust(illust) => Address::Illust(*illust),
            Route::Novel(novel) => Address::Novel(*novel),
            Route::IllustSeries { user, series } => Address::IllustSeries {
                user: *user,
                series: *series,
            },
            Route::NovelSeries(series) => Address::NovelSeries(*series),
            Route::User { user, tab } => match tab {
                UserTab::Illusts => Address::User(*user),
                UserTab::Manga => Address::UserWorks {
                    user: *user,
                    work: Work::Manga,
                },
                UserTab::Novels => Address::UserWorks {
                    user: *user,
                    work: Work::Novel,
                },
                UserTab::Bookmarks => Address::UserBookmarks {
                    user: *user,
                    work: Work::Illust,
                },
                UserTab::Following => Address::User(*user),
            },
        }
    }

    pub(crate) fn from_address(address: Address, me: Option<UserId>) -> Route {
        match address {
            Address::Home(work) => Route::Home(work),
            Address::Illust(illust) => Route::Illust(illust),
            Address::Novel(novel) => Route::Novel(novel),
            Address::IllustSeries { user, series } => Route::IllustSeries { user, series },
            Address::NovelSeries(series) => Route::NovelSeries(series),
            Address::User(user) => Route::User {
                user,
                tab: UserTab::Illusts,
            },
            Address::UserWorks { user, work } => Route::User {
                user,
                tab: match work {
                    Work::Illust => UserTab::Illusts,
                    Work::Manga => UserTab::Manga,
                    Work::Novel => UserTab::Novels,
                },
            },
            Address::UserBookmarks { user, work } if Some(user) == me => Route::Bookmarks {
                work,
                visibility: Visibility::Public,
                tag: None,
            },
            Address::UserBookmarks { user, .. } => Route::User {
                user,
                tab: UserTab::Bookmarks,
            },
            Address::Following(work) => Route::Following {
                work,
                visibility: None,
            },
            Address::Ranking { work, chart } => Route::Ranking {
                work,
                chart,
                date: None,
            },
            Address::Search { word, work } => Route::Search(Search::new(word, work)),
            Address::Notifications => Route::Notifications,
        }
    }
}

impl social_surface::Route for Route {
    fn home() -> Route {
        Route::Home(Work::Illust)
    }

    fn same_page(&self, other: &Route) -> bool {
        match (self, other) {
            (Route::Home(_), Route::Home(_))
            | (Route::Following { .. }, Route::Following { .. })
            | (Route::Ranking { .. }, Route::Ranking { .. })
            | (Route::Bookmarks { .. }, Route::Bookmarks { .. })
            | (Route::Discover(_), Route::Discover(_)) => true,
            (Route::Search(a), Route::Search(b)) => a.word == b.word,
            (Route::User { user: a, .. }, Route::User { user: b, .. }) => a == b,
            _ => self == other,
        }
    }
}
