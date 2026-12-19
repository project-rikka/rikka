use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use youtube_api::{ChannelHeader, ChannelId, ChannelTab, TabKind};

use super::grid::{Grid, feed};
use super::{empty, listing};
use crate::feeds::{FeedKey, Head};
use crate::nav::Place;
use crate::pictures::{framed, round};
use crate::tube::Tube;
use crate::watch::subscribe_button;

const BANNER_SHARE: f32 = 6.2;
const AVATAR: f32 = 120.0;

pub(crate) fn view(tube: &Tube, id: &ChannelId, tab: Option<&str>) -> Element {
    let key = FeedKey::Channel {
        id: id.clone(),
        tab: tab.map(str::to_owned),
    };
    let listing = match listing(tube, &key) {
        Ok(listing) => listing,
        Err(unready) => return unready.view(),
    };
    let Head::Channel { header, tabs } = &listing.head else {
        return super::waiting();
    };
    let head = header_block(tube, header, tabs, tab);
    if listing.entries.is_empty() {
        return column! {
            container(head).padding(Inset::all(super::grid::PADDING)).fill_width();
            empty(MaterialSymbol::VIDEO_LIBRARY, tr!("youtube.channel.empty")).grow(1.0);
        }
        .fill()
        .any();
    }
    feed(tube, &key, listing, Grid::Tiles, Some(head))
}

fn header_block(
    tube: &Tube,
    header: &ChannelHeader,
    tabs: &[ChannelTab],
    tab: Option<&str>,
) -> Element {
    let width = super::content_width(tube);
    let subscribed = tube.subscribed_to(&header.id, header.subscribed);
    let facts = [
        header.handle.as_deref(),
        header.subscribers.as_deref(),
        header.videos.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" • ");
    let id = header.id.clone();
    let shown = tabs
        .iter()
        .position(|candidate| Some(candidate.params.as_str()) == tab)
        .or_else(|| {
            tabs.iter()
                .position(|candidate| candidate.kind == TabKind::Home)
        })
        .unwrap_or(0);
    let tab_row = row_of(
        tabs.iter()
            .enumerate()
            .map(|(index, candidate)| {
                let params = match candidate.kind {
                    TabKind::Home => None,
                    _ => Some(candidate.params.clone()),
                };
                let id = id.clone();
                let lit = index == shown;
                let face = text(candidate.title.clone()).label().semibold().no_wrap();
                let face = match lit {
                    true => face.color(palette().text),
                    false => face.muted(),
                };
                column! {
                    button(face)
                        .ghost()
                        .on_press(move |tube: &mut Tube| {
                            tube.go(Place::Channel {
                                id: id.clone(),
                                tab: params.clone(),
                            })
                        });
                    container(spacer())
                        .height(2.0)
                        .background(match lit {
                            true => palette().text,
                            false => Color::TRANSPARENT,
                        })
                        .fill_width();
                }
                .any()
            })
            .collect::<Vec<_>>(),
    )
    .gap(Space::TIGHT);
    column! {
        if !header.banner.is_empty() {
            framed(&header.banner, width, width / BANNER_SHARE, 14.0);
        }
        row! {
            round(&header.avatar, &header.name, AVATAR);
            column! {
                row! {
                    text(header.name.clone()).display().bold().no_wrap();
                    if header.verified {
                        icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(20.0)).color(palette().text_muted);
                    }
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                text(facts).label().muted();
                header.description.clone().map(|description| {
                    container(text(description).label().muted())
                        .max_height(Length::px(20.0))
                        .clip_content()
                });
                subscribe_button(Some(header.id.clone()), subscribed);
            }
            .gap(Space::TIGHT)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center)
        .fill_width();
        tab_row;
        rule();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
