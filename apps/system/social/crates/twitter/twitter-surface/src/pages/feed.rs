use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::column;
use twitter_core::{Cursor, Entry, Post, TweetId};

use crate::app::Twitter;
use crate::feeds::{FeedKey, Loading, Timeline};
use crate::pages::header::Tabs;
use crate::pages::lists::list_row;
use crate::pages::notifications::notification_row;
use crate::pages::people::user_row;
use crate::posts::{self, Joints};
use crate::sidebar::trend_row;

const ESTIMATE: f32 = 120.0;
const TAIL: u64 = u64::MAX;
const LEAD: u64 = u64::MAX - 1;
const REFRESHING: u64 = u64::MAX - 2;

#[derive(Clone, Default)]
pub(crate) struct Surroundings {
    pub(crate) lead: Option<Rc<dyn Fn() -> Element>>,
    pub(crate) empty: Option<Label>,
    pub(crate) after: Option<TweetId>,
}

#[derive(Clone)]
enum Cell {
    Lead,
    Refreshing,
    Entry(Entry),
    Tail(Tail),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tail {
    Loading,
    End,
}

pub(crate) fn page(
    twitter: &Twitter,
    key: FeedKey,
    bar: Element,
    tabs: Option<Tabs>,
    surroundings: Surroundings,
) -> Element {
    let content = body(twitter, key, surroundings);
    let (content, strip) = match tabs {
        Some(Tabs { selected, strip }) => (page_stack(selected, content).fill().any(), Some(strip)),
        None => (content, None),
    };
    column! {
        bar;
        strip;
        rule();
        content.grow(1.0).fill_width();
    }
    .fill()
    .any()
}

pub(crate) fn body(twitter: &Twitter, key: FeedKey, surroundings: Surroundings) -> Element {
    let Some(timeline) = twitter.feeds().timeline(&key) else {
        return motion::swap("loading", container(spinner()).center().fill());
    };
    if timeline.is_empty() {
        if timeline.loading != Loading::Idle {
            return match &surroundings.lead {
                Some(_) => list(timeline, key, surroundings),
                None => motion::swap("loading", container(spinner()).center().fill()),
            };
        }
        if surroundings.lead.is_none() {
            return empty(timeline, &key, &surroundings);
        }
    }
    list(timeline, key, surroundings)
}

fn empty(timeline: &Timeline, key: &FeedKey, surroundings: &Surroundings) -> Element {
    match &timeline.error {
        Some(error) => {
            let retry = key.clone();
            motion::swap(
                "error",
                status_page(MaterialSymbol::ERROR, error.clone())
                    .tint(palette().danger)
                    .action(
                        button(text(tr!("twitter.retry"))).secondary().on_press(
                            move |twitter: &mut Twitter| twitter.retry_feed(retry.clone()),
                        ),
                    )
                    .fill(),
            )
        }
        None => motion::swap(
            "empty",
            status_page(
                MaterialSymbol::INBOX,
                surroundings
                    .empty
                    .clone()
                    .unwrap_or_else(|| tr!("twitter.feed.empty")),
            )
            .fill(),
        ),
    }
}

fn list(timeline: &Timeline, key: FeedKey, surroundings: Surroundings) -> Element {
    let mut cells: Vec<Cell> = Vec::with_capacity(timeline.page.entries.len() + 2);
    if surroundings.lead.is_some() {
        cells.push(Cell::Lead);
    }
    if timeline.loading == Loading::Newer {
        cells.push(Cell::Refreshing);
    }
    let skipped = surroundings.after.map_or(0, |focal| {
        timeline
            .page
            .entries
            .iter()
            .position(|entry| entry.mentions_tweet(focal))
            .map_or(0, |at| at + 1)
    });
    cells.extend(
        timeline
            .page
            .entries
            .iter()
            .skip(skipped)
            .cloned()
            .map(Cell::Entry),
    );
    if matches!(timeline.loading, Loading::First | Loading::Older) {
        cells.push(Cell::Tail(Tail::Loading));
    } else if timeline.exhausted && !timeline.page.entries.is_empty() {
        cells.push(Cell::Tail(Tail::End));
    } else if let Some(error) = &timeline.error {
        cells.push(Cell::Entry(Entry::More(Cursor(error.clone()))));
    }
    if timeline.page.entries.is_empty()
        && timeline.loading == Loading::Idle
        && timeline.error.is_none()
    {
        cells.push(Cell::Tail(Tail::End));
    }
    let names: Rc<[u64]> = cells
        .iter()
        .map(|cell| match cell {
            Cell::Lead => LEAD,
            Cell::Refreshing => REFRESHING,
            Cell::Entry(entry) => hash_of(entry.key()),
            Cell::Tail(_) => TAIL,
        })
        .collect();
    let count = cells.len();
    let cells: Rc<[Cell]> = cells.into();
    let lead = surroundings.lead.clone();
    let empty = surroundings.empty.clone();
    let failed = timeline.error.is_some();
    let feed = key.clone();
    let older = key.clone();
    let list = lazy_column(count, move |slot| match &cells[slot.index] {
        Cell::Lead => lead.as_ref().map_or_else(|| spacer().any(), |lead| lead()),
        Cell::Refreshing => container(spinner())
            .center()
            .height(56.0)
            .fill_width()
            .any(),
        Cell::Entry(Entry::More(cursor)) if failed && slot.index + 1 == count => {
            retry_row(feed.clone(), cursor.0.clone())
        }
        Cell::Entry(entry) => entry_row(&feed, entry),
        Cell::Tail(Tail::Loading) => container(spinner())
            .center()
            .height(72.0)
            .fill_width()
            .any(),
        Cell::Tail(Tail::End) => match (&empty, count) {
            (Some(message), 2) => container(
                text(message.clone())
                    .muted()
                    .align(TextAlign::Center)
                    .fill_width(),
            )
            .padding(Inset::all(Space::WIDE))
            .fill_width()
            .any(),
            _ => spacer().height(96.0).any(),
        },
    })
    .estimate(ESTIMATE)
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .shows(hash_of(&key))
    .place(&timeline.place)
    .on_approach_end(move |twitter: &mut Twitter| {
        skip_view();
        twitter.load(older.clone(), Loading::Older);
    })
    .fill_width()
    .grow(1.0);
    motion::swap("list", list.fill())
}

fn retry_row(key: FeedKey, error: String) -> Element {
    column! {
        text(error).caption().danger().align(TextAlign::Center).fill_width();
        button(text(tr!("twitter.retry")))
            .secondary()
            .on_press(move |twitter: &mut Twitter| twitter.load(key.clone(), Loading::Older));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::all(Space::LOOSE))
    .fill_width()
    .any()
}

pub(crate) fn entry_row(feed: &FeedKey, entry: &Entry) -> Element {
    match entry {
        Entry::Post(post) => posts::row(post, Joints::default()),
        Entry::Thread(thread) => thread_rows(feed, &thread.posts, thread.more.as_ref()),
        Entry::User(user) => user_row(user),
        Entry::Trend(trend) => column_of([trend_row(trend), rule().any()])
            .fill_width()
            .any(),
        Entry::List(list) => list_row(list),
        Entry::Notification(notification) => notification_row(notification),
        Entry::More(cursor) => more_row(feed, cursor),
    }
}

fn thread_rows(feed: &FeedKey, posts: &[Post], more: Option<&Cursor>) -> Element {
    let last = posts.len().saturating_sub(1);
    let mut rows: Vec<Element> = posts
        .iter()
        .enumerate()
        .map(|(index, post)| {
            posts::row(
                post,
                Joints {
                    above: index > 0,
                    below: index < last || more.is_some(),
                    rule: index == last && more.is_none(),
                },
            )
        })
        .collect();
    if let Some(cursor) = more {
        rows.push(more_row(feed, cursor));
    }
    column_of(rows).fill_width().any()
}

fn more_row(feed: &FeedKey, cursor: &Cursor) -> Element {
    let feed = feed.clone();
    let cursor = cursor.clone();
    column! {
        container(text(tr!("twitter.feed.show-more")).label().color(crate::brand::accent()))
            .padding(Inset::xy(Space::LOOSE, Space::NORMAL))
            .on_press(move |twitter: &mut Twitter| twitter.expand_thread(feed.clone(), cursor.clone()))
            .fill_width();
        rule();
    }
    .fill_width()
    .any()
}
