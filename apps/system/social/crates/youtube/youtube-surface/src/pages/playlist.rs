use std::ops::Range;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use youtube_api::{PlaylistId, PlaylistPage, Video};

use super::listing;
use crate::cards::{ROW_THUMB, video_row};
use crate::feeds::{FeedKey, Head, Status};
use crate::nav::Place;
use crate::pictures::framed;
use crate::tube::Tube;

const PANEL: f32 = 360.0;
const PADDING: f32 = 24.0;

pub(crate) fn view(tube: &Tube, id: &PlaylistId) -> Element {
    let key = FeedKey::Playlist(id.clone());
    let listing = match listing(tube, &key) {
        Ok(listing) => listing,
        Err(unready) => return unready.view(),
    };
    let Head::Playlist(page) = &listing.head else {
        return super::waiting();
    };
    let videos: Vec<Video> = listing
        .items()
        .into_iter()
        .filter_map(|item| match item {
            youtube_api::Item::Video(video) => Some(video.clone()),
            _ => None,
        })
        .collect();
    let more = listing.continuation.is_some() || listing.status == Status::More;
    let first = videos.first().cloned();
    let count = videos.len() + usize::from(more);
    let playlist = id.clone();
    let grown = key.clone();
    let list = lazy_column(count, move |slot| match videos.get(slot.index) {
        Some(video) => {
            row! {
                text((slot.index + 1).to_string()).caption().muted().align(TextAlign::Center).width(28.0);
                container(video_row(video, ROW_THUMB, false, Some(&playlist)))
                    .grow(1.0)
                    .min_width(0.0);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center)
            .fill_width()
            .any()
        }
        None => container(spinner()).center().padding(Inset::all(Space::LOOSE)).fill_width().any(),
    })
    .estimate(ROW_THUMB * 9.0 / 16.0 + 8.0)
    .gap(Space::SNUG)
    .place(&tube.here().page_place)
    .shows(&key)
    .on_visible(move |tube: &mut Tube, shown: Range<usize>| {
        if shown.end + 3 >= count {
            tube.grow(&grown);
        } else {
            skip_view();
        }
    })
    .grow(1.0)
    .fill_height();
    row! {
        panel(page, first, id);
        list;
    }
    .gap(PADDING)
    .padding(Inset::all(PADDING))
    .fill()
    .any()
}

fn panel(page: &PlaylistPage, first: Option<Video>, id: &PlaylistId) -> Element {
    let playlist = id.clone();
    let owner = page.owner.clone();
    container(
        column! {
            framed(&page.thumbnails, PANEL - 32.0, (PANEL - 32.0) * 9.0 / 16.0, 12.0);
            text(page.title.clone()).title().bold();
            owner.map(|owner| {
                let channel = owner.id.clone();
                container(text(owner.name.clone()).label().semibold()).on_press(move |tube: &mut Tube| {
                    if let Some(id) = channel.clone() {
                        tube.go(Place::Channel { id, tab: None });
                    }
                })
            });
            text(page.details.join(" • ")).caption().muted();
            first.map(|first| {
                button(row! {
                    icon(MaterialSymbol::PLAY_ARROW).extent(Length::px(20.0));
                    text(tr!("youtube.playlist.play-all")).label().semibold();
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center))
                .primary()
                .on_press(move |tube: &mut Tube| tube.watch(&first, Some(playlist.clone())))
            });
            page.description.clone().map(|description| text(description).caption().muted());
        }
        .gap(Space::SNUG)
        .fill_width(),
    )
    .padding(Inset::all(16.0))
    .radius(Corner::Window)
    .background(palette().surface_variant)
    .width(PANEL)
    .any()
}
