use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{Quoted, Tweet};

use crate::app::Twitter;
use crate::posts::{badge, text};
use crate::{format, pictures};

const FACE: f32 = 20.0;
const THUMB: f32 = 96.0;

pub(crate) fn quoted(twitter: &Twitter, quoted: &Quoted, width: f32) -> Element {
    match quoted {
        Quoted::Unavailable(reason) => container(text(reason.clone()).label().muted())
            .padding(Inset::all(Space::NORMAL))
            .background(palette().surface_variant)
            .radius(Corner::Panel)
            .fill_width()
            .any(),
        Quoted::Tweet(tweet) => quoted_tweet(twitter, tweet, width),
    }
}

fn quoted_tweet(twitter: &Twitter, tweet: &Arc<Tweet>, width: f32) -> Element {
    let id = tweet.id;
    let thumb = tweet
        .media
        .first()
        .and_then(|media| pictures::picture(&media.picture, THUMB))
        .map(|picture| {
            picture
                .image()
                .fit(ImageFit::Cover)
                .radius(Corner::Control.radius())
                .size(Length::px(THUMB), Length::px(THUMB))
        });
    let head = row! {
        pictures::face(&tweet.author, FACE);
        text(tweet.author.name.clone()).label().bold().no_wrap().shrink(1.0);
        badge(&tweet.author, 16.0);
        text(format!("@{} · {}", tweet.author.handle, format::since(tweet.created_at)))
            .label()
            .muted()
            .no_wrap()
            .shrink(1.0);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center);
    let body = row! {
        if !tweet.text.is_empty() {
            container(text::post(twitter, tweet, 15.0)).grow(1.0);
        }
        thumb;
    }
    .gap(Space::SNUG)
    .fill_width();
    container(
        column! {
            head;
            body;
        }
        .gap(Space::TIGHT)
        .padding(Inset::all(Space::NORMAL))
        .fill_width(),
    )
    .radius(Corner::Panel)
    .border(1.0, palette().outline)
    .clip_content()
    .on_press(move |twitter: &mut Twitter| twitter.open_tweet(id))
    .width(width)
    .any()
}
