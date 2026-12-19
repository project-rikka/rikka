use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::grid::{Grid, feed};
use super::{empty, listing};
use crate::feeds::Head;
use crate::nav::Place;
use crate::tube::Tube;

pub(crate) fn view(tube: &Tube, place: &Place) -> Element {
    let Place::Search { query, filter } = place else {
        return Element::empty();
    };
    let Some(key) = tube.feed_key(place) else {
        return Element::empty();
    };
    let listing = match listing(tube, &key) {
        Ok(listing) => listing,
        Err(unready) => return unready.view(),
    };
    if listing.entries.is_empty() {
        return empty(
            MaterialSymbol::SEARCH_OFF,
            tr!("youtube.search.none", query = query.as_str()),
        );
    }
    let (filters, corrected) = match &listing.head {
        Head::Results { filters, corrected } => (filters.clone(), corrected.clone()),
        _ => (Vec::new(), None),
    };
    let asked = query.clone();
    let cleared = query.clone();
    let clear = filter.is_some().then(|| {
        button(text(tr!("youtube.search.clear-filters")).label())
            .ghost()
            .small()
            .on_press(move |tube: &mut Tube| tube.search_for(cleared.clone(), None))
    });
    let head = column! {
        row! {
            menu_button(
                row! {
                    icon(MaterialSymbol::TUNE).extent(Length::px(18.0));
                    text(tr!("youtube.search.filters")).label().semibold();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center),
                move || {
                    filters
                        .iter()
                        .map(|group| {
                            let query = asked.clone();
                            menu_item(group.title.clone()).items(
                                group
                                    .options
                                    .iter()
                                    .map(|option| {
                                        let params = option.params.clone();
                                        let query = query.clone();
                                        menu_item(option.label.clone())
                                            .selected(option.selected)
                                            .on_press(move |tube: &mut Tube| tube.search_for(query.clone(), params.clone()))
                                    })
                                    .collect::<Vec<_>>(),
                            )
                        })
                        .collect()
                },
            )
            .secondary()
            .small();
            clear;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        corrected.map(|corrected| text(tr!("youtube.search.showing", query = corrected.as_str())).label().muted());
    }
    .gap(Space::SNUG)
    .padding(Inset::edges(Space::NONE, Space::NONE, Space::SNUG, Space::NONE))
    .fill_width()
    .any();
    feed(tube, &key, listing, Grid::List, Some(head))
}
