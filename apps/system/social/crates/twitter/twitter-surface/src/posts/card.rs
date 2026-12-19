use std::sync::Arc;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use twitter_core::{Card, LinkCard, Poll, Tweet};

use crate::app::Twitter;
use crate::{brand, format, pictures};

const LARGE_IMAGE_ASPECT: f32 = 1.91;
const SMALL_IMAGE: f32 = 130.0;

pub(crate) fn card(tweet: &Arc<Tweet>, width: f32) -> Option<Element> {
    match tweet.card.as_ref()? {
        Card::Link(link) => Some(link_card(link, width)),
        Card::Poll(poll) => Some(poll_view(tweet, poll)),
    }
}

fn link_card(link: &LinkCard, width: f32) -> Element {
    let url = link.url.clone();
    let caption = column! {
        if !link.domain.is_empty() {
            text(link.domain.clone()).caption().muted().no_wrap();
        }
        text(link.title.clone()).label().no_wrap();
        if !link.description.is_empty() && !link.large {
            text(link.description.clone()).caption().muted();
        }
    }
    .gap(Space::HAIR)
    .padding(Inset::all(Space::NORMAL))
    .grow(1.0);
    let picture = link
        .image
        .as_ref()
        .and_then(|image| pictures::picture(image, width));
    let body = match (link.large, picture) {
        (true, Some(picture)) => column! {
            picture.image()
                .fit(ImageFit::Cover)
                .size(Length::px(width), Length::px(width / LARGE_IMAGE_ASPECT));
            caption;
        }
        .any(),
        (false, Some(picture)) => row! {
            picture.image()
                .fit(ImageFit::Cover)
                .size(Length::px(SMALL_IMAGE), Length::px(SMALL_IMAGE));
            caption;
        }
        .align_items(Align::Center)
        .any(),
        (_, None) => caption.any(),
    };
    container(body)
        .radius(Corner::Panel)
        .clip_content()
        .border(1.0, palette().outline)
        .on_press(move |twitter: &mut Twitter| twitter.follow_url(url.clone()))
        .width(width)
        .any()
}

fn poll_view(tweet: &Arc<Tweet>, poll: &Poll) -> Element {
    let total = poll.total_votes();
    let finished = poll.closed
        || poll
            .ends_at
            .is_some_and(|ends| ends <= jiff::Timestamp::now());
    let shows_results = finished || poll.voted.is_some();
    let leading = poll
        .choices
        .iter()
        .map(|choice| choice.votes)
        .max()
        .unwrap_or(0);
    let rows = poll.choices.iter().enumerate().map(|(index, choice)| {
        if shows_results {
            let share = if total == 0 { 0.0 } else { choice.votes as f32 / total as f32 };
            let winning = choice.votes == leading && total > 0;
            let label = row! {
                text(choice.label.clone()).label().weight(if winning { font::BOLD } else { font::REGULAR }).grow(1.0);
                if poll.voted == Some(index) {
                    icon(MaterialSymbol::CHECK_CIRCLE).extent(Length::px(16.0)).color(palette().text);
                }
                text(format!("{:.0}%", share * 100.0)).label().weight(if winning { font::BOLD } else { font::REGULAR }).tabular();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::xy(Space::SNUG, Space::TIGHT))
            .fill_width();
            column! {
                label;
                progress(share).color(if winning { brand::accent() } else { palette().outline }).fill_width();
            }
            .gap(Space::HAIR)
            .fill_width()
            .any()
        } else {
            let poll = poll.clone();
            let tweet = tweet.id;
            button(text(choice.label.clone()).label().bold().color(brand::accent()))
                .secondary()
                .on_press(move |twitter: &mut Twitter| twitter.vote(tweet, poll.clone(), index))
                .fill_width()
                .any()
        }
    });
    let summary = match (finished, poll.ends_at) {
        (true, _) | (false, None) => {
            tr!("twitter.poll.votes-final", count = total as i64).to_string()
        }
        (false, Some(ends)) => format!(
            "{} · {}",
            tr!("twitter.poll.votes", count = total as i64),
            format::remaining(ends)
        ),
    };
    column! {
        column_of(rows).gap(Space::SNUG).fill_width();
        text(summary).caption().muted();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}
