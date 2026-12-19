use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use youtube_api::Video;

use super::grid::{Grid, PADDING, feed};
use super::{empty, listing};
use crate::cards::{ROW_THUMB, video_row};
use crate::feeds::FeedKey;
use crate::tube::Tube;

pub(crate) fn subscriptions(tube: &Tube) -> Element {
    if !tube.is_signed_in() {
        return sign_in_prompt(
            MaterialSymbol::SUBSCRIPTIONS,
            tr!("youtube.library.subscriptions-prompt"),
        );
    }
    signed(
        tube,
        &FeedKey::Subscriptions,
        Grid::Tiles,
        tr!("youtube.library.subscriptions-empty"),
    )
}

pub(crate) fn playlists(tube: &Tube) -> Element {
    if !tube.is_signed_in() {
        return sign_in_prompt(
            MaterialSymbol::PLAYLIST_PLAY,
            tr!("youtube.library.playlists-prompt"),
        );
    }
    signed(
        tube,
        &FeedKey::Playlists,
        Grid::Tiles,
        tr!("youtube.library.playlists-empty"),
    )
}

pub(crate) fn history(tube: &Tube) -> Element {
    if tube.is_signed_in() {
        return signed(
            tube,
            &FeedKey::History,
            Grid::List,
            tr!("youtube.library.history-empty"),
        );
    }
    local_history(tube)
}

fn signed(tube: &Tube, key: &FeedKey, grid: Grid, nothing: Label) -> Element {
    match listing(tube, key) {
        Ok(listing) if listing.entries.is_empty() => empty(MaterialSymbol::VIDEO_LIBRARY, nothing),
        Ok(listing) => feed(tube, key, listing, grid, None),
        Err(unready) => unready.view(),
    }
}

fn sign_in_prompt(symbol: MaterialSymbol, message: Label) -> Element {
    container(
        column! {
            status_page(symbol, message);
            button(text(tr!("youtube.account.sign-in")).label().semibold())
                .primary()
                .on_press(|tube: &mut Tube| tube.sign_in());
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .center()
    .fill()
    .any()
}

fn local_history(tube: &Tube) -> Element {
    let videos: Vec<Video> = tube
        .library
        .history()
        .iter()
        .map(|watched| watched.video.clone())
        .collect();
    let header = row! {
        text(tr!("youtube.nav.history")).title().bold().grow(1.0);
        button(text(tr!("youtube.library.clear-history")).label())
            .secondary()
            .enabled(!videos.is_empty())
            .on_press(|tube: &mut Tube| {
                motion::reshape();
                tube.library.clear_history();
                tube.save_library();
            });
    }
    .align_items(Align::Center)
    .fill_width();
    if videos.is_empty() {
        return column! {
            header;
            status_page(MaterialSymbol::HISTORY, tr!("youtube.library.history-empty")).grow(1.0);
        }
        .gap(Space::LOOSE)
        .padding(Inset::all(PADDING))
        .fill()
        .any();
    }
    let count = videos.len();
    column! {
        header;
        lazy_column(count, move |slot| {
            let video = &videos[slot.index];
            let forgotten = video.id.clone();
            row! {
                container(video_row(video, ROW_THUMB, false, None)).grow(1.0).min_width(0.0);
                button(icon(MaterialSymbol::CLOSE).extent(Length::px(18.0)))
                    .ghost()
                    .icon_only()
                    .on_press(move |tube: &mut Tube| {
                        motion::reshape();
                        tube.library.forget(&forgotten);
                        tube.save_library();
                    })
                    .tooltip(tr!("youtube.library.forget"));
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width()
            .any()
        })
        .estimate(ROW_THUMB * 9.0 / 16.0 + 8.0)
        .gap(Space::SNUG)
        .place(&tube.here().page_place)
        .shows("history")
        .grow(1.0)
        .fill_width();
    }
    .gap(Space::LOOSE)
    .padding(Inset::all(PADDING))
    .fill()
    .any()
}
