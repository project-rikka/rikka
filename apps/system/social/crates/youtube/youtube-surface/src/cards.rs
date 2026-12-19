use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_text::TextSpan;
use rikka_widgets::{column, row};
use youtube_api::{ChannelCard, ChannelRef, Item, PlaylistCard, PlaylistId, Rich, Video};

use crate::nav::Place;
use crate::pictures::{framed, round};
use crate::tube::Tube;
use crate::wording::{badge, byline};

pub(crate) const TILE: f32 = 320.0;
pub(crate) const SHORT_TILE: f32 = 200.0;
pub(crate) const ROW_THUMB: f32 = 168.0;
pub(crate) const RESULT_THUMB: f32 = 360.0;
const LIVE_RED: Color = Color::rgb(0.80, 0.0, 0.0);
const AVATAR: f32 = 36.0;
const LABEL_LINE: f32 = 20.0;
const CAPTION_LINE: f32 = 17.0;
const LINE_SHARE: f32 = 1.4;

pub(crate) fn lit(glyph: Icon, on: bool) -> Icon {
    match on {
        true => glyph.filled(),
        false => glyph,
    }
}

pub(crate) fn clamp(content: Text, lines: f32, line: f32) -> Element {
    container(content)
        .max_height(Length::px(lines * line))
        .clip_content()
        .any()
}

fn overlay_badge(label: Label, live: bool) -> Element {
    container(
        text(label)
            .caption()
            .semibold()
            .no_wrap()
            .color(Color::WHITE),
    )
    .padding(Inset::xy(Space::TIGHT, Space::HAIR))
    .radius(Corner::Detail)
    .background(match live {
        true => LIVE_RED,
        false => Color::BLACK.with_alpha(0.78),
    })
    .any()
}

pub(crate) fn thumbnail(video: &Video, width: f32) -> Element {
    let height = width * 9.0 / 16.0;
    let radius = (width / 28.0).clamp(6.0, 12.0);
    let mut layers = vec![framed(&video.thumbnails, width, height, radius)];
    if let Some((label, live)) = badge(video) {
        layers.push(
            container(overlay_badge(label, live))
                .align_x(Align::End)
                .align_y(Align::End)
                .padding(Inset::all(Space::TIGHT))
                .size(Length::px(width), Length::px(height))
                .position(0.0, 0.0)
                .any(),
        );
    }
    if let Some(watched) = video.watched.filter(|watched| *watched > 0) {
        let share = f32::from(watched.min(100)) / 100.0;
        layers.push(
            container(
                container(spacer())
                    .background(palette().danger)
                    .size(Length::px(width * share), Length::px(3.0)),
            )
            .background(Color::WHITE.with_alpha(0.4))
            .size(Length::px(width), Length::px(3.0))
            .position(0.0, height - 3.0)
            .any(),
        );
    }
    container(column_of(layers).size(Length::px(width), Length::px(height)))
        .radius(radius)
        .clip_content()
        .any()
}

pub(crate) fn channel_name(channel: &ChannelRef) -> Element {
    let link = channel.id.clone();
    let name = row! {
        text(channel.name.clone()).caption().muted().no_wrap().shrink(1.0).min_width(0.0);
        if channel.verified {
            icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(12.0)).color(palette().text_muted);
        }
    }
    .gap(Space::HAIR)
    .align_items(Align::Center);
    match link {
        Some(id) => container(name)
            .on_press(move |tube: &mut Tube| {
                tube.go(Place::Channel {
                    id: id.clone(),
                    tab: None,
                })
            })
            .any(),
        None => name.any(),
    }
}

pub(crate) fn video_tile(video: &Video, width: f32) -> Element {
    let watched = video.clone();
    let avatar = video
        .channel
        .as_ref()
        .filter(|channel| !channel.avatar.is_empty())
        .map(|channel| round(&channel.avatar, &channel.name, AVATAR));
    let body = column! {
        thumbnail(video, width);
        row! {
            avatar;
            column! {
                clamp(text(video.title.clone()).label().semibold(), 2.0, LABEL_LINE);
                video.channel.as_ref().map(channel_name);
                text(byline(video)).caption().muted().no_wrap();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::NORMAL)
        .padding(Inset::edges(Space::NORMAL, Space::HAIR, Space::NORMAL, Space::HAIR))
        .fill_width();
    }
    .width(width);
    container(body)
        .radius(Corner::Panel)
        .on_press(move |tube: &mut Tube| tube.watch(&watched, None))
        .any()
}

pub(crate) fn video_row(
    video: &Video,
    thumb: f32,
    snippet: bool,
    playlist: Option<&PlaylistId>,
) -> Element {
    let watched = video.clone();
    let queued = playlist.cloned();
    container(
        row! {
            thumbnail(video, thumb);
            column! {
                clamp(
                    text(video.title.clone()).text_size(title_size(thumb)).semibold(),
                    2.0,
                    title_size(thumb) * LINE_SHARE,
                );
                text(byline(video)).caption().muted().no_wrap();
                video.channel.as_ref().map(|channel| row! {
                    if thumb >= RESULT_THUMB && !channel.avatar.is_empty() {
                        round(&channel.avatar, &channel.name, 24.0);
                    }
                    channel_name(channel);
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center));
                if snippet {
                    video.snippet.clone().map(|snippet| clamp(text(snippet).caption().muted(), 2.0, CAPTION_LINE));
                }
            }
            .gap(Space::TIGHT)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Start)
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |tube: &mut Tube| tube.watch(&watched, queued.clone()))
    .fill_width()
    .any()
}

fn title_size(thumb: f32) -> f32 {
    match thumb >= RESULT_THUMB {
        true => 18.0,
        false => 14.0,
    }
}

pub(crate) fn short_tile(video: &Video, width: f32) -> Element {
    let height = width * 16.0 / 9.0;
    let watched = video.clone();
    container(
        column! {
            framed(&video.thumbnails, width, height, 12.0);
            clamp(text(video.title.clone()).label().semibold(), 2.0, LABEL_LINE);
            video.views.clone().map(|views| text(views).caption().muted().no_wrap());
        }
        .gap(Space::TIGHT)
        .width(width),
    )
    .radius(Corner::Panel)
    .on_press(move |tube: &mut Tube| tube.watch(&watched, None))
    .any()
}

pub(crate) fn channel_card(channel: &ChannelCard) -> Element {
    let id = channel.id.clone();
    container(
        row! {
            container(round(&channel.avatar, &channel.name, 120.0)).width(RESULT_THUMB).center();
            column! {
                row! {
                    text(channel.name.clone()).text_size(18.0).semibold().no_wrap();
                    if channel.verified {
                        icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(14.0)).color(palette().text_muted);
                    }
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                text([channel.handle.as_deref(), channel.subscribers.as_deref()]
                    .into_iter()
                    .flatten()
                    .collect::<Vec<_>>()
                    .join(" • "))
                .caption()
                .muted();
            }
            .gap(Space::TIGHT)
            .grow(1.0)
            .min_width(0.0);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |tube: &mut Tube| tube.go(Place::Channel { id: id.clone(), tab: None }))
    .fill_width()
    .any()
}

pub(crate) fn playlist_card(playlist: &PlaylistCard, width: f32) -> Element {
    let id = playlist.id.clone();
    let height = width * 9.0 / 16.0;
    let mut layers = vec![framed(&playlist.thumbnails, width, height, 12.0)];
    if let Some(count) = &playlist.count {
        let badge = container(
            row! {
                icon(MaterialSymbol::PLAYLIST_PLAY).extent(Length::px(16.0)).color(Color::WHITE);
                text(count.clone()).caption().semibold().no_wrap().color(Color::WHITE);
            }
            .gap(Space::HAIR)
            .align_items(Align::Center),
        )
        .padding(Inset::xy(Space::TIGHT, Space::HAIR))
        .radius(Corner::Detail)
        .background(Color::BLACK.with_alpha(0.78));
        layers.push(
            container(badge)
                .align_x(Align::End)
                .align_y(Align::End)
                .padding(Inset::all(Space::TIGHT))
                .size(Length::px(width), Length::px(height))
                .position(0.0, 0.0)
                .any(),
        );
    }
    container(
        column! {
            column_of(layers).size(Length::px(width), Length::px(height));
            clamp(text(playlist.title.clone()).label().semibold(), 2.0, LABEL_LINE);
            playlist.channel.as_ref().map(channel_name);
        }
        .gap(Space::TIGHT)
        .width(width),
    )
    .radius(Corner::Panel)
    .on_press(move |tube: &mut Tube| tube.go(Place::Playlist(id.clone())))
    .any()
}

pub(crate) fn tile(item: &Item, width: f32) -> Element {
    match item {
        Item::Video(video) if video.is_short() => short_tile(video, width.min(SHORT_TILE)),
        Item::Video(video) => video_tile(video, width),
        Item::Channel(channel) => channel_card(channel),
        Item::Playlist(playlist) => playlist_card(playlist, width),
    }
}

pub(crate) fn rich(content: &Rich) -> Element {
    let spans: Vec<TextSpan> = content
        .links
        .iter()
        .map(|link| TextSpan::new(link.range.clone()).color(palette().accent))
        .collect();
    let ranges: Vec<std::ops::Range<usize>> = content
        .links
        .iter()
        .map(|link| link.range.clone())
        .collect();
    let targets: Arc<[youtube_api::Target]> = content
        .links
        .iter()
        .map(|link| link.target.clone())
        .collect();
    rich_text(content.text.clone())
        .spans(spans)
        .links(ranges)
        .on_link(move |tube: &mut Tube, index: usize| {
            if let Some(target) = targets.get(index) {
                tube.follow(target);
            }
        })
        .selectable(content.text.clone())
        .fill_width()
        .any()
}
