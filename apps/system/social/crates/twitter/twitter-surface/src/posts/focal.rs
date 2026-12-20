use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_client::Engagers;
use twitter_core::{Post, Tweet};

use crate::app::Twitter;
use crate::format;
use crate::navigation::Route;
use crate::posts::{actions, avatar_button, badge, card, lock, media, quote, text};

const FOCAL_TEXT: f32 = 17.0;
const FOCAL_CONTENT: f32 = 600.0 - 16.0 * 2.0;

pub(crate) fn focal(twitter: &Twitter, post: &Post) -> Element {
    let tweet = &post.tweet;
    let handle = tweet.author.handle.clone();
    let head = row! {
        avatar_button(&tweet.author);
        container(
            column! {
                row! {
                    text(tweet.author.name.clone()).label().bold().no_wrap().shrink(1.0);
                    badge(&tweet.author, 18.0);
                    lock(&tweet.author, 14.0);
                }
                .gap(Space::TIGHT)
                .align_items(Align::Center);
                text(format!("@{}", tweet.author.handle)).label().muted().no_wrap();
            },
        )
        .on_press(move |twitter: &mut Twitter| twitter.open_profile(handle.clone()))
        .grow(1.0);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    let mut when = format::moment(tweet.created_at);
    if let Some(views) = tweet.counts.views {
        when = format!(
            "{when} · {}",
            tr!(
                "twitter.post.view-count",
                count = views as i64,
                shown = format::count(views).as_str()
            )
        );
    }
    column! {
        head;
        if let Some(notice) = &tweet.notice {
            text(notice.clone()).caption().muted();
        }
        if !tweet.text.is_empty() {
            text::post(twitter, tweet, FOCAL_TEXT);
        }
        media::grid(twitter, tweet, FOCAL_CONTENT);
        card::card(tweet, FOCAL_CONTENT);
        tweet.quoted.as_ref().map(|quoted| quote::quoted(twitter, quoted, FOCAL_CONTENT));
        if let Some(note) = &tweet.note {
            text::rich(note, 14.0, 0);
        }
        row! {
            text(when).label().muted();
            if tweet.is_edited() {
                text(tr!("twitter.post.edited")).label().muted();
            }
        }
        .gap(Space::SNUG);
        rule();
        stats(tweet);
        actions(twitter, tweet, true);
        rule();
    }
    .gap(Space::NORMAL)
    .padding(Inset::edges(
        Space::NORMAL,
        Space::NORMAL,
        Space::NONE,
        Space::NORMAL,
    ))
    .fill_width()
    .any()
}

fn stats(tweet: &Arc<Tweet>) -> Element {
    let counts = tweet.counts;
    let id = tweet.id;
    let entry = |count: u64, label: Label, kind: Option<Engagers>| -> Option<Element> {
        (count > 0).then(|| {
            let shown = row! {
                text(rikka_format::group_digits(&count.to_string())).label().bold().tabular().odometer(Counting::Value(count as f64));
                text(label).label().muted();
            }
            .gap(Space::TIGHT);
            match kind {
                Some(kind) => container(shown)
                    .on_press(move |twitter: &mut Twitter| twitter.open(Route::Engagers { tweet: id, kind }))
                    .any(),
                None => shown.any(),
            }
        })
    };
    let pieces: Vec<Element> = [
        entry(
            counts.reposts,
            tr!("twitter.post.reposts", count = counts.reposts as i64),
            Some(Engagers::Reposts),
        ),
        entry(
            counts.quotes,
            tr!("twitter.post.quotes", count = counts.quotes as i64),
            None,
        ),
        entry(
            counts.likes,
            tr!("twitter.post.likes", count = counts.likes as i64),
            Some(Engagers::Likes),
        ),
        entry(
            counts.bookmarks,
            tr!("twitter.post.bookmarks", count = counts.bookmarks as i64),
            None,
        ),
    ]
    .into_iter()
    .flatten()
    .collect();
    if pieces.is_empty() {
        return spacer().any();
    }
    column! {
        row_of(pieces).gap(Space::LOOSE).fill_width();
        rule();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
