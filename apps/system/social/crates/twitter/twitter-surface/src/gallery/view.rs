use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_format::format_duration;
use rikka_widgets::row;
use social_lightbox::Picture;
use social_surface::pictures::{fetched, fetching};
use twitter_core::{Media, MediaKind, PictureSize};

use crate::app::Twitter;
use crate::gallery::{Gallery, photos};
use crate::{desk, pictures};

const CONTROLS: f32 = 40.0;
const FACE: f32 = 36.0;

pub(crate) fn lightbox(twitter: &Twitter) -> Element {
    let Some(viewing) = twitter.gallery().viewing() else {
        return Element::empty();
    };
    let tweet = Arc::clone(&viewing.tweet);
    let count = photos(&tweet).count();
    let Some((_, media)) = photos(&tweet).nth(viewing.index) else {
        return Element::empty();
    };
    let full = media.picture_url(PictureSize::Large);
    let picture = Picture::new(full.clone(), fetching(&full))
        .preview(fetched(&media.picture_url(PictureSize::Small)))
        .stated(media.width, media.height);
    let author = &tweet.author;
    let saved = media.clone();
    let thumbnailed = Arc::clone(&tweet);
    social_lightbox::lightbox(picture)
        .album(viewing.index, count)
        .thumbnails(move |at| {
            let (_, media) = photos(&thumbnailed).nth(at)?;
            fetched(&media.picture_url(PictureSize::Thumb)).map(ImageSource::from)
        })
        .header(
            pictures::face(author, FACE),
            author.name.clone(),
            format!("@{}", author.handle),
        )
        .caption(media.alt.clone())
        .link(media.download_url())
        .notice(desk::toast_banner(twitter))
        .on_show(|gallery: &mut Gallery, at: usize| gallery.show(at))
        .on_save(move |twitter: &mut Twitter| twitter.save_media(saved.clone()))
        .on_close(|gallery: &mut Gallery| gallery.close())
        .on_failure(|twitter: &mut Twitter, message: String| twitter.show_toast(message))
        .build()
}

pub(crate) fn video_frame(gallery: &Gallery, media: &Media, width: f32, height: f32) -> Element {
    let Some(controller) = gallery.video() else {
        return spacer().any();
    };
    let looping = matches!(media.kind, MediaKind::Gif { .. });
    let paused = gallery.is_paused();
    let mut layers = vec![
        video(controller)
            .fit(ImageFit::Contain)
            .size(Length::px(width), Length::px(height))
            .any(),
    ];
    if gallery.is_buffering() {
        layers.push(
            container(spinner())
                .center()
                .size(Length::px(width), Length::px(height))
                .position(0.0, 0.0)
                .any(),
        );
    }
    if !looping {
        let (position, duration) = gallery.position();
        let clock = match duration {
            Some(duration) => format!(
                "{} / {}",
                format_duration(position),
                format_duration(duration)
            ),
            None => format_duration(position),
        };
        layers.push(
            row! {
                button(
                    icon(if paused { MaterialSymbol::PLAY_ARROW } else { MaterialSymbol::PAUSE })
                        .extent(Length::px(20.0))
                        .color(Color::WHITE),
                )
                .icon_only()
                .ghost()
                .small()
                .on_press(|gallery: &mut Gallery| gallery.toggle_pause());
                text(clock).caption().color(Color::WHITE).tabular();
                spacer().grow(1.0);
                button(icon(MaterialSymbol::STOP).extent(Length::px(20.0)).color(Color::WHITE))
                    .icon_only()
                    .ghost()
                    .small()
                    .on_press(|gallery: &mut Gallery| gallery.stop());
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::SNUG, Space::NONE))
            .background(Color::rgba(0.0, 0.0, 0.0, 0.55))
            .size(Length::px(width), Length::px(CONTROLS))
            .position(0.0, height - CONTROLS)
            .any(),
        );
    }
    container(column_of(layers))
        .background(Color::BLACK)
        .size(Length::px(width), Length::px(height))
        .on_press(|gallery: &mut Gallery| gallery.toggle_pause())
        .any()
}
