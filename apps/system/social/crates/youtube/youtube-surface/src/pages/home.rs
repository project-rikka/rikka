use rikka_app::prelude::*;
use rikka_widgets::column;

use super::grid::{Grid, PADDING, feed};
use super::{empty, listing};
use crate::account::Session;
use crate::feeds::{FeedKey, Topic};
use crate::nav::Place;
use crate::tube::Tube;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Chip {
    Home,
    Topic(Topic),
}

pub(crate) fn view(tube: &Tube) -> Element {
    if matches!(tube.session, Session::Connecting) {
        return super::waiting();
    }
    let Some(key) = tube.feed_key(&Place::Home) else {
        return super::waiting();
    };
    page(tube, Chip::Home, &key)
}

pub(crate) fn explore(tube: &Tube, topic: Topic) -> Element {
    page(tube, Chip::Topic(topic), &FeedKey::Explore(topic))
}

fn page(tube: &Tube, chosen: Chip, key: &FeedKey) -> Element {
    let bar = chips(tube, chosen);
    let body = match listing(tube, key) {
        Ok(listing) if listing.entries.is_empty() => {
            empty(MaterialSymbol::SMART_DISPLAY, tr!("youtube.home.empty"))
        }
        Ok(listing) => feed(tube, key, listing, Grid::Tiles, None),
        Err(unready) => unready.view(),
    };
    column! {
        bar;
        motion::swap(key, body).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

fn chips(tube: &Tube, chosen: Chip) -> Element {
    let home_label = match (tube.is_signed_in(), tube.feed_key(&Place::Home)) {
        (true, _) => tr!("youtube.home.all"),
        (false, Some(FeedKey::ForYou)) => tr!("youtube.home.for-you"),
        (false, _) => tr!("youtube.home.popular"),
    };
    let mut chips = vec![chip(home_label, chosen == Chip::Home, Place::Home)];
    let guest_home =
        !tube.is_signed_in() && tube.feed_key(&Place::Home) == Some(FeedKey::Explore(Topic::Music));
    chips.extend(
        Topic::ALL
            .into_iter()
            .filter(|topic| !(guest_home && *topic == Topic::Music))
            .map(|topic| {
                chip(
                    topic.label(),
                    chosen == Chip::Topic(topic),
                    Place::Explore(topic),
                )
            }),
    );
    container(row_of(chips).gap(Space::SNUG).align_items(Align::Center))
        .padding(Inset::edges(Space::SNUG, PADDING, Space::NONE, PADDING))
        .fill_width()
        .any()
}

fn chip(label: Label, chosen: bool, place: Place) -> Element {
    let face = text(label).label().semibold().no_wrap();
    let pressed = move |tube: &mut Tube| tube.root(place.clone());
    match chosen {
        true => button(face).primary().small().on_press(pressed).any(),
        false => button(face).secondary().small().on_press(pressed).any(),
    }
}
