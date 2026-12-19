mod detail;
mod explore;
mod feed;
mod header;
mod lists;
mod notifications;
mod people;
mod profile;

use std::rc::Rc;

use rikka_app::prelude::*;
use twitter_client::{Feed, People, SearchTab};
use twitter_core::NotificationTab;

use crate::app::Twitter;
use crate::feeds::FeedKey;
use crate::navigation::{Destination, Route};
use crate::{chats, composer};
use feed::Surroundings;

pub(crate) fn view(twitter: &Twitter) -> Element {
    let nav = twitter.nav();
    let route = nav.top().clone();
    let depth = nav.depth();
    let spot = match (depth, route.destination()) {
        (1, Some(destination)) => Destination::ALL
            .iter()
            .position(|known| *known == destination)
            .unwrap_or(0),
        _ => 0,
    };
    page_stack((depth, spot), page(twitter, &route).fill())
        .fill()
        .any()
}

fn page(twitter: &Twitter, route: &Route) -> Element {
    match route {
        Route::Home(feed) => {
            let tabs = header::tabs(
                route.tab(),
                [tr!("twitter.home.for-you"), tr!("twitter.home.following")],
                |twitter: &mut Twitter, index: usize| {
                    let feed = if index == 0 {
                        Feed::ForYou
                    } else {
                        Feed::Following
                    };
                    twitter.retab(Route::Home(feed));
                },
            );
            feed::page(
                twitter,
                FeedKey::Home(*feed),
                header::bar(twitter, tr!("twitter.nav.home"), None).any(),
                Some(tabs),
                Surroundings {
                    lead: Some(Rc::new(composer::inline)),
                    empty: Some(tr!("twitter.feed.empty")),
                    after: None,
                },
            )
        }
        Route::Explore => explore::view(twitter),
        Route::Search { query, tab } => explore::search(twitter, query, *tab),
        Route::Notifications(tab) => {
            let tabs = header::tabs(
                route.tab(),
                [
                    tr!("twitter.notifications.all"),
                    tr!("twitter.notifications.verified"),
                    tr!("twitter.notifications.mentions"),
                ],
                |twitter: &mut Twitter, index: usize| {
                    let tab = NotificationTab::ALL
                        .get(index)
                        .copied()
                        .unwrap_or(NotificationTab::All);
                    twitter.retab(Route::Notifications(tab));
                },
            );
            feed::page(
                twitter,
                FeedKey::Notifications(*tab),
                header::bar(twitter, tr!("twitter.nav.notifications"), None).any(),
                Some(tabs),
                Surroundings::default(),
            )
        }
        Route::Messages => component(|twitter: &Twitter| twitter, chats::view)
            .fill()
            .any(),
        Route::Bookmarks => {
            let subtitle = twitter.me().map(|me| format!("@{}", me.handle));
            feed::page(
                twitter,
                FeedKey::Bookmarks,
                header::bar(twitter, tr!("twitter.nav.bookmarks"), subtitle).any(),
                None,
                Surroundings::default(),
            )
        }
        Route::Lists => lists::own(twitter),
        Route::List(list) => lists::list(twitter, *list),
        Route::ListMembers(list) => lists::members(twitter, *list),
        Route::UserLists(handle) => lists::of_user(twitter, handle),
        Route::Profile { handle, tab } => profile::view(twitter, handle, *tab),
        Route::People { handle, kind } => people::page(twitter, handle, *kind),
        Route::Tweet(tweet) => detail::view(twitter, *tweet),
        Route::Engagers { tweet, kind } => people::engagers(twitter, *tweet, *kind),
    }
}

pub(crate) fn search_tab_label(tab: SearchTab) -> Label {
    match tab {
        SearchTab::Top => tr!("twitter.search.top"),
        SearchTab::Latest => tr!("twitter.search.latest"),
        SearchTab::People => tr!("twitter.search.people"),
        SearchTab::Media => tr!("twitter.search.media"),
        SearchTab::Lists => tr!("twitter.search.lists"),
    }
}

pub(crate) fn people_label(kind: People) -> Label {
    match kind {
        People::Followers => tr!("twitter.profile.followers"),
        People::Following => tr!("twitter.profile.following"),
    }
}
