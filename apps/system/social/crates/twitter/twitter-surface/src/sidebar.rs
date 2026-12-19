use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{Entry, Trend, User};

use crate::app::Twitter;
use crate::feeds::FeedKey;
use crate::navigation::Route;
use crate::pictures;

const SHOWN_TRENDS: usize = 8;
const SUGGESTED: usize = 6;
const FACE: f32 = 32.0;

pub(crate) fn view(twitter: &Twitter) -> Element {
    let searching = matches!(twitter.nav().top(), Route::Explore | Route::Search { .. });
    column! {
        if !searching {
            search_box(twitter);
        }
        trends_card(twitter);
    }
    .gap(Space::NORMAL)
    .padding(Inset::xy(Space::LOOSE, Space::SNUG))
    .fill_height()
    .any()
}

pub(crate) fn search_box(twitter: &Twitter) -> Element {
    let search = twitter.search();
    let suggestions = search
        .suggestions
        .as_ref()
        .map(|found| suggestions(&found.users, &found.queries));
    column! {
        search_field(&search.draft)
            .placeholder(tr!("twitter.search.placeholder"))
            .on_change(Twitter::typed_search)
            .on_submit(Twitter::submit_search)
            .fill_width();
        collapsible(suggestions).fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn suggestions(users: &[Arc<User>], queries: &[String]) -> Element {
    let mut rows: Vec<Element> = queries
        .iter()
        .take(SUGGESTED)
        .map(|query| {
            let asked = query.clone();
            container(
                row! {
                    icon(MaterialSymbol::SEARCH).extent(Length::px(20.0)).color(palette().text_muted);
                    text(query.clone()).label().no_wrap();
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            )
            .padding(Inset::xy(Space::NORMAL, Space::SNUG))
            .on_press(move |twitter: &mut Twitter| twitter.open_search(asked.clone()))
            .fill_width()
            .any()
        })
        .collect();
    rows.extend(users.iter().take(SUGGESTED).map(|user| {
        let handle = user.handle.clone();
        container(
            row! {
                pictures::face(user, FACE);
                column! {
                    text(user.name.clone()).label().bold().no_wrap();
                    text(format!("@{}", user.handle)).caption().muted().no_wrap();
                }
                .grow(1.0);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::NORMAL, Space::SNUG))
        .on_press(move |twitter: &mut Twitter| {
            twitter.close_suggestions();
            twitter.open_profile(handle.clone());
        })
        .fill_width()
        .any()
    }));
    if rows.is_empty() {
        return column_of(Vec::<Element>::new()).any();
    }
    container(column_of(rows).fill_width())
        .background(palette().surface)
        .radius(Corner::Panel)
        .border(1.0, palette().outline)
        .fill_width()
        .any()
}

fn trends_card(twitter: &Twitter) -> Element {
    let trends: Vec<Trend> = twitter
        .feeds()
        .timeline(&FeedKey::Trends)
        .map(|timeline| {
            timeline
                .page
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Trend(trend) => Some(trend.clone()),
                    _ => None,
                })
                .take(SHOWN_TRENDS)
                .collect()
        })
        .unwrap_or_default();
    let body = match trends.is_empty() {
        true => container(spinner())
            .center()
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any(),
        false => column_of(trends.iter().map(trend_row)).fill_width().any(),
    };
    container(column! {
        container(text(tr!("twitter.trends.title")).title().bold())
            .padding(Inset::xy(Space::NORMAL, Space::SNUG));
        motion::swap(trends.is_empty(), body);
        container(text(tr!("twitter.trends.more")).label().color(crate::brand::accent()))
            .padding(Inset::all(Space::NORMAL))
            .on_press(|twitter: &mut Twitter| twitter.go(crate::navigation::Destination::Explore))
            .fill_width();
    }
    .fill_width())
    .background(palette().surface)
    .radius(Corner::Panel)
    .border(1.0, palette().outline)
    .fill_width()
    .any()
}

pub(crate) fn trend_row(trend: &Trend) -> Element {
    let query = trend.query.clone();
    container(
        column! {
            if let Some(context) = &trend.context {
                text(context.clone()).caption().muted().no_wrap();
            }
            text(trend.name.clone()).label().bold().no_wrap();
            if let Some(volume) = &trend.volume {
                text(volume.clone()).caption().muted().no_wrap();
            }
        }
        .gap(Space::HAIR),
    )
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .on_press(move |twitter: &mut Twitter| twitter.open_search(query.clone()))
    .fill_width()
    .any()
}
