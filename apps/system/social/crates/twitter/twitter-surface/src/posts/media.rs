use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_format::format_duration;
use rikka_widgets::{column, row};
use twitter_core::{Media, MediaKind, Tweet};

use crate::app::Twitter;
use crate::gallery::video_frame;
use crate::pictures;

const GAP: f32 = 2.0;
const TALLEST: f32 = 510.0;
const WIDEST: f32 = 0.35;
const NARROWEST: f32 = 0.5;
const GRID: f32 = 288.0;

pub(crate) fn grid(twitter: &Twitter, tweet: &Arc<Tweet>, width: f32) -> Option<Element> {
    let media = &tweet.media;
    let first = media.first()?;
    let gallery = twitter.gallery();
    let tile = |index: usize, width: f32, height: f32| -> Element {
        let item = &media[index];
        let shown = if gallery.is_playing(item) {
            video_frame(gallery, item, width, height)
        } else {
            still(tweet, index, item, width, height)
        };
        container(shown)
            .size(Length::px(width), Length::px(height))
            .clip_content()
            .any()
    };
    let half = (width - GAP) / 2.0;
    let body = match media.len() {
        1 => {
            let aspect = first.aspect();
            let height = (width / aspect).clamp(width * WIDEST, TALLEST);
            let shown = (height * aspect).clamp(width * NARROWEST, width);
            tile(0, shown, height)
        }
        2 => row! {
            tile(0, half, GRID);
            tile(1, half, GRID);
        }
        .gap(GAP)
        .any(),
        3 => row! {
            tile(0, half, GRID);
            column! {
                tile(1, half, (GRID - GAP) / 2.0);
                tile(2, half, (GRID - GAP) / 2.0);
            }
            .gap(GAP);
        }
        .gap(GAP)
        .any(),
        _ => column! {
            row! {
                tile(0, half, (GRID - GAP) / 2.0);
                tile(1, half, (GRID - GAP) / 2.0);
            }
            .gap(GAP);
            row! {
                tile(2, half, (GRID - GAP) / 2.0);
                tile(3, half, (GRID - GAP) / 2.0);
            }
            .gap(GAP);
        }
        .gap(GAP)
        .any(),
    };
    Some(
        container(body)
            .radius(Corner::Panel)
            .clip_content()
            .border(1.0, palette().outline)
            .align_self(Align::Start)
            .any(),
    )
}

fn still(tweet: &Arc<Tweet>, index: usize, media: &Media, width: f32, height: f32) -> Element {
    let picture = pictures::picture(&media.picture, width.max(height));
    let image_view = match picture {
        Some(picture) => picture
            .image()
            .fit(ImageFit::Cover)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => container(spacer())
            .background(palette().surface_variant)
            .size(Length::px(width), Length::px(height))
            .any(),
    };
    let overlay = match &media.kind {
        MediaKind::Photo => None,
        MediaKind::Video { duration, .. } => {
            Some(play_badge(duration.map(format_duration), width, height))
        }
        MediaKind::Gif { .. } => Some(play_badge(Some("GIF".to_owned()), width, height)),
    };
    let alt = media.alt.clone();
    let mut layers = vec![image_view];
    if let Some(overlay) = overlay {
        layers.extend(overlay);
    }
    let tweet = Arc::clone(tweet);
    let pressed = media.clone();
    let mut framed = container(column_of(layers))
        .size(Length::px(width), Length::px(height))
        .on_press(move |twitter: &mut Twitter| match pressed.kind {
            MediaKind::Photo => twitter.view_media(Arc::clone(&tweet), index),
            MediaKind::Video { .. } | MediaKind::Gif { .. } => {
                twitter.play(Arc::clone(&tweet), pressed.clone());
            }
        })
        .any();
    if let Some(alt) = alt {
        framed = framed.tooltip(alt).any();
    }
    framed
}

const CAPTION_HEIGHT: f32 = 22.0;
const PLAY_BUTTON: f32 = 28.0;
const CAPTION_MARGIN: f32 = 8.0;

fn play_badge(caption: Option<String>, width: f32, height: f32) -> Vec<Element> {
    let center = container(
        icon(MaterialSymbol::PLAY_ARROW)
            .extent(Length::px(32.0))
            .color(Color::WHITE),
    )
    .padding(Inset::all(Space::SNUG))
    .background(crate::brand::accent())
    .radius(PLAY_BUTTON);
    let mut layers = vec![
        container(center)
            .center()
            .size(Length::px(width), Length::px(height))
            .position(0.0, 0.0)
            .any(),
    ];
    if let Some(caption) = caption {
        layers.push(
            container(text(caption).caption().bold().color(Color::WHITE).no_wrap())
                .padding(Inset::xy(Space::TIGHT, Space::HAIR))
                .background(Color::rgba(0.0, 0.0, 0.0, 0.7))
                .radius(Corner::Control)
                .height(CAPTION_HEIGHT)
                .position(CAPTION_MARGIN, height - CAPTION_HEIGHT - CAPTION_MARGIN)
                .any(),
        );
    }
    layers
}
