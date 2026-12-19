use std::rc::Rc;
use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{List, ListId};

use crate::app::Twitter;
use crate::feeds::FeedKey;
use crate::navigation::Route;
use crate::pages::feed::{self, Surroundings};
use crate::pages::header;
use crate::{format, pictures};

const THUMB: f32 = 48.0;
const BANNER_ASPECT: f32 = 3.0;

pub(crate) fn list_row(list: &Arc<List>) -> Element {
    let id = list.id;
    let picture = list
        .banner
        .as_ref()
        .and_then(|banner| pictures::picture(banner, THUMB));
    let thumb = match picture {
        Some(picture) => picture
            .image()
            .fit(ImageFit::Cover)
            .radius(Corner::Control.radius())
            .size(Length::px(THUMB), Length::px(THUMB))
            .any(),
        None => container(
            icon(MaterialSymbol::LIST_ALT)
                .extent(Length::px(24.0))
                .color(palette().text_muted),
        )
        .center()
        .background(palette().surface_variant)
        .radius(Corner::Control)
        .size(Length::px(THUMB), Length::px(THUMB))
        .any(),
    };
    let cell = container(
        row! {
            thumb;
            column! {
                row! {
                    text(list.name.clone()).label().bold().no_wrap().shrink(1.0);
                    if list.private {
                        icon(MaterialSymbol::LOCK).extent(Length::px(14.0)).color(palette().text);
                    }
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                if let Some(owner) = &list.owner {
                    row! {
                        pictures::face(owner, 16.0);
                        text(owner.name.clone()).caption().bold().no_wrap();
                        text(format!("@{}", owner.handle)).caption().muted().no_wrap();
                    }
                    .gap(Space::TIGHT)
                    .align_items(Align::Center);
                }
            }
            .gap(Space::HAIR)
            .grow(1.0);
            if list.pinned {
                icon(MaterialSymbol::PUSH_PIN).extent(Length::px(18.0)).color(crate::brand::accent());
            }
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .padding(Inset::all(Space::NORMAL))
        .fill_width(),
    )
    .on_press(move |twitter: &mut Twitter| twitter.open(Route::List(id)))
    .fill_width();
    column_of([cell.any(), rule().any()]).fill_width().any()
}

pub(crate) fn own(twitter: &Twitter) -> Element {
    let subtitle = twitter.me().map(|me| format!("@{}", me.handle));
    feed::page(
        twitter,
        FeedKey::OwnLists,
        header::bar(twitter, tr!("twitter.nav.lists"), subtitle).any(),
        None,
        Surroundings {
            empty: Some(tr!("twitter.lists.empty")),
            ..Surroundings::default()
        },
    )
}

pub(crate) fn of_user(twitter: &Twitter, handle: &str) -> Element {
    feed::page(
        twitter,
        FeedKey::UserLists(handle.to_lowercase()),
        header::bar(
            twitter,
            tr!("twitter.nav.lists"),
            Some(format!("@{handle}")),
        )
        .any(),
        None,
        Surroundings {
            empty: Some(tr!("twitter.lists.empty")),
            ..Surroundings::default()
        },
    )
}

pub(crate) fn list(twitter: &Twitter, id: ListId) -> Element {
    let info = twitter.feeds().list(id).cloned();
    let title = info.as_ref().map_or_else(
        || tr!("twitter.lists.list").to_string(),
        |list| list.name.clone(),
    );
    let subtitle = info
        .as_ref()
        .and_then(|list| list.owner.as_ref())
        .map(|owner| format!("@{}", owner.handle));
    let lead = info.map(|list| {
        let list = Arc::new(list);
        Rc::new(move || component_with(|twitter: &Twitter| twitter, Head(Arc::clone(&list)), head))
            as Rc<dyn Fn() -> Element>
    });
    column! {
        header::bar(twitter, title, subtitle);
        rule();
        feed::body(
            twitter,
            FeedKey::List(id),
            Surroundings {
                lead,
                empty: Some(tr!("twitter.lists.no-posts")),
                after: None,
            },
        )
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}

#[derive(Clone, Debug)]
struct Head(Arc<List>);

impl PartialEq for Head {
    fn eq(&self, other: &Head) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

fn head(twitter: &Twitter, head: &Head) -> Element {
    let list = &head.0;
    let id = list.id;
    let mine = list
        .owner
        .as_ref()
        .is_some_and(|owner| twitter.me().is_some_and(|me| me.id == owner.id));
    let banner = list
        .banner
        .as_ref()
        .and_then(|banner| pictures::picture(banner, crate::desk::CENTER_WIDTH))
        .map(|picture| {
            picture
                .image()
                .fit(ImageFit::Cover)
                .size(
                    Length::FILL,
                    Length::px(crate::desk::CENTER_WIDTH / BANNER_ASPECT),
                )
                .any()
        });
    let following = list.following;
    let action = (!mine).then(|| {
        let pressed = button(
            text(if following {
                tr!("twitter.lists.unfollow")
            } else {
                tr!("twitter.lists.follow")
            })
            .label()
            .bold(),
        )
        .on_press(move |twitter: &mut Twitter| twitter.subscribe_list(id, !following));
        match following {
            true => pressed.secondary().any(),
            false => pressed.primary().any(),
        }
    });
    let members = list.members.unwrap_or(0);
    let subscribers = list.subscribers.unwrap_or(0);
    column! {
        banner;
        column! {
            text(list.name.clone()).title().bold();
            if !list.description.is_empty() {
                text(list.description.clone()).label();
            }
            if let Some(owner) = &list.owner {
                row! {
                    pictures::face(owner, 20.0);
                    text(owner.name.clone()).label().bold();
                    text(format!("@{}", owner.handle)).label().muted();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
            }
            row! {
                container(
                    row! {
                        text(format::count(members)).label().bold();
                        text(tr!("twitter.lists.members", count = members as i64)).label().muted();
                    }
                    .gap(Space::TIGHT),
                )
                .on_press(move |twitter: &mut Twitter| twitter.open(Route::ListMembers(id)));
                row! {
                    text(format::count(subscribers)).label().bold();
                    text(tr!("twitter.lists.followers", count = subscribers as i64)).label().muted();
                }
                .gap(Space::TIGHT);
            }
            .gap(Space::LOOSE);
            action;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::all(Space::NORMAL))
        .fill_width();
        rule();
    }
    .fill_width()
    .any()
}

pub(crate) fn members(twitter: &Twitter, id: ListId) -> Element {
    let title = twitter.feeds().list(id).map_or_else(
        || tr!("twitter.lists.list").to_string(),
        |list| list.name.clone(),
    );
    feed::page(
        twitter,
        FeedKey::ListMembers(id),
        header::bar(twitter, tr!("twitter.lists.members-title"), Some(title)).any(),
        None,
        Surroundings::default(),
    )
}
