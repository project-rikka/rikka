use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_client::SearchTab;

use crate::app::Twitter;
use crate::feeds::FeedKey;
use crate::navigation::Route;
use crate::pages::feed::{self, Surroundings};
use crate::pages::{header, search_tab_label};
use crate::sidebar::search_box;

pub(crate) fn view(twitter: &Twitter) -> Element {
    column! {
        container(search_box(twitter)).padding(Inset::xy(Space::NORMAL, Space::SNUG)).fill_width();
        container(text(tr!("twitter.trends.title")).title().bold())
            .padding(Inset::xy(Space::NORMAL, Space::SNUG));
        rule();
        feed::body(twitter, FeedKey::Trends, Surroundings::default()).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

pub(crate) fn search(twitter: &Twitter, query: &str, tab: SearchTab) -> Element {
    let selected = SearchTab::ALL
        .iter()
        .position(|known| *known == tab)
        .unwrap_or(0);
    let asked = query.to_owned();
    let tabs = header::tabs(
        selected,
        SearchTab::ALL.iter().map(|tab| search_tab_label(*tab)),
        move |twitter: &mut Twitter, index: usize| {
            let tab = SearchTab::ALL.get(index).copied().unwrap_or(SearchTab::Top);
            twitter.retab(Route::Search {
                query: asked.clone(),
                tab,
            });
        },
    );
    let bar = row! {
        if twitter.nav().can_go_back() {
            button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Twitter::back)
                .tooltip(tr!("twitter.back"));
        }
        container(search_box(twitter)).grow(1.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Start)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width();
    feed::page(
        twitter,
        FeedKey::Search {
            query: query.to_owned(),
            tab,
        },
        bar.any(),
        Some(tabs),
        Surroundings {
            empty: Some(tr!("twitter.search.no-results", query = query)),
            ..Surroundings::default()
        },
    )
}
