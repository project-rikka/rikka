use bilibili_api::{SearchKind, SearchOrder};
use rikka_app::prelude::*;
use rikka_widgets::row;

use super::grid::{self, Mode};
use super::{framed, tabs_strip};
use crate::hub::Bili;
use crate::nav::Route;

const KINDS: [SearchKind; 3] = [SearchKind::Videos, SearchKind::Users, SearchKind::Live];

fn order_label(order: SearchOrder) -> Label {
    match order {
        SearchOrder::Relevance => tr!("bilibili.search.relevance"),
        SearchOrder::Views => tr!("bilibili.search.views"),
        SearchOrder::Newest => tr!("bilibili.search.newest"),
        SearchOrder::Danmaku => tr!("bilibili.search.danmaku"),
        SearchOrder::Favorites => tr!("bilibili.search.favorites"),
    }
}

pub(crate) fn view(bili: &Bili, query: &str, kind: SearchKind, order: SearchOrder) -> Element {
    let route = Route::Search {
        query: query.to_owned(),
        kind,
        order,
    };
    let Some(source) = route.source() else {
        return spacer().any();
    };
    let searched = query.to_owned();
    let tabs = tabs_strip(
        vec![
            tr!("bilibili.search.videos"),
            tr!("bilibili.search.users"),
            tr!("bilibili.search.live"),
        ],
        KINDS.iter().position(|known| *known == kind).unwrap_or(0),
        move |bili: &mut Bili, index: usize| {
            bili.retab(Route::Search {
                query: searched.clone(),
                kind: KINDS.get(index).copied().unwrap_or_default(),
                order: SearchOrder::Relevance,
            });
        },
    );
    let searched = query.to_owned();
    let orders = (kind == SearchKind::Videos).then(|| {
        let items: Vec<MenuItem> = SearchOrder::ALL
            .iter()
            .map(|choice| {
                let choice = *choice;
                let searched = searched.clone();
                menu_item(order_label(choice))
                    .selected(choice == order)
                    .on_press(move |bili: &mut Bili| {
                        bili.retab(Route::Search {
                            query: searched.clone(),
                            kind,
                            order: choice,
                        })
                    })
            })
            .collect();
        menu_button(
            row! {
                text(order_label(order)).label().no_wrap();
                icon(MaterialSymbol::EXPAND_MORE).extent(Length::px(18.0));
            }
            .gap(Space::HAIR)
            .align_items(Align::Center),
            move || items.clone(),
        )
        .secondary()
        .small()
        .indicator(false)
    });
    let strip = row! {
        tabs;
        spacer().grow(1.0);
        orders;
    }
    .align_items(Align::Center)
    .fill_width()
    .any();
    let mode = match kind {
        SearchKind::Videos => Mode::List,
        SearchKind::Users | SearchKind::Live => Mode::Tiles,
    };
    let body = grid::feed(bili, &source, mode, None, tr!("bilibili.search.nothing"));
    framed(bili, query.to_owned(), None, Some(strip), body)
}
