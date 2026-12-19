use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_client::{Engagers, People};
use twitter_core::{TweetId, User};

use crate::app::Twitter;
use crate::feeds::{FeedKey, Profile};
use crate::navigation::Route;
use crate::pages::feed::{self, Surroundings};
use crate::pages::header;
use crate::pages::people_label;
use crate::pages::profile::relation_button;
use crate::pictures;
use crate::posts::{FACE, badge};

pub(crate) fn user_row(user: &Arc<User>) -> Element {
    component_with(|twitter: &Twitter| twitter, Row(Arc::clone(user)), row_view)
}

#[derive(Clone, Debug)]
struct Row(Arc<User>);

impl PartialEq for Row {
    fn eq(&self, other: &Row) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn row_view(twitter: &Twitter, row: &Row) -> Element {
    let user = &row.0;
    let mine = twitter.me().is_some_and(|me| me.id == user.id);
    let handle = user.handle.clone();
    let cell = container(
        row! {
            pictures::face(user, FACE);
            column! {
                row! {
                    column! {
                        row! {
                            text(user.name.clone()).label().bold().no_wrap().shrink(1.0);
                            badge(user, 18.0);
                        }
                        .gap(Space::TIGHT)
                        .align_items(Align::Center);
                        row! {
                            text(format!("@{}", user.handle)).label().muted().no_wrap();
                            if user.relationship.followed_by {
                                container(text(tr!("twitter.profile.follows-you")).caption().muted())
                                    .padding(Inset::xy(Space::TIGHT, Space::HAIR))
                                    .background(palette().surface_variant)
                                    .radius(Corner::Control);
                            }
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center);
                    }
                    .grow(1.0);
                    if !mine {
                        relation_button(user, false);
                    }
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
                if !user.bio.is_empty() {
                    text(user.bio.text().to_owned()).label();
                }
            }
            .gap(Space::TIGHT)
            .grow(1.0);
        }
        .gap(Space::SNUG)
        .padding(Inset::all(Space::NORMAL))
        .fill_width(),
    )
    .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
    .fill_width();
    column_of([cell.any(), rule().any()]).fill_width().any()
}

pub(crate) fn page(twitter: &Twitter, handle: &str, kind: People) -> Element {
    let title = match twitter.feeds().profile(handle) {
        Some(Profile::Ready(user)) => user.name.clone(),
        _ => format!("@{handle}"),
    };
    let route_handle = handle.to_owned();
    let tabs = header::tabs(
        kind as usize,
        [
            people_label(People::Followers),
            people_label(People::Following),
        ],
        move |twitter: &mut Twitter, index: usize| {
            let kind = if index == 0 {
                People::Followers
            } else {
                People::Following
            };
            twitter.retab(Route::People {
                handle: route_handle.clone(),
                kind,
            });
        },
    );
    feed::page(
        twitter,
        FeedKey::People {
            handle: handle.to_lowercase(),
            kind,
        },
        header::bar(twitter, title, Some(format!("@{handle}"))).any(),
        Some(tabs),
        Surroundings::default(),
    )
}

pub(crate) fn engagers(twitter: &Twitter, tweet: TweetId, kind: Engagers) -> Element {
    let tabs = header::tabs(
        kind as usize,
        [
            tr!("twitter.engagers.likes"),
            tr!("twitter.engagers.reposts"),
        ],
        move |twitter: &mut Twitter, index: usize| {
            let kind = if index == 0 {
                Engagers::Likes
            } else {
                Engagers::Reposts
            };
            twitter.retab(Route::Engagers { tweet, kind });
        },
    );
    feed::page(
        twitter,
        FeedKey::Engagers { tweet, kind },
        header::bar(twitter, tr!("twitter.engagers.title"), None).any(),
        Some(tabs),
        Surroundings {
            empty: Some(tr!("twitter.engagers.empty")),
            ..Surroundings::default()
        },
    )
}
