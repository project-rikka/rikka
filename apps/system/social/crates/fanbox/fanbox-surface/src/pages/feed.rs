use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use fanbox_api::Post;
use fanbox_client::Feed;
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::column;

use super::cards::{CARD_CAPTION, COVER_RATIO, post_card};
use super::{PADDING, content_width, framed};
use crate::hub::Fanbox;

const GAP: f32 = 20.0;
const LEAST_CARD: f32 = 300.0;
const PREFETCH: usize = 2;
const HEAD: u64 = u64::MAX;
const TAIL: u64 = u64::MAX - 1;

#[derive(Clone)]
enum Line {
    Head,
    Cards(Vec<Arc<Post>>),
    Loading,
    End,
    Empty,
    Failed(String, bool),
}

#[derive(Clone, PartialEq)]
struct CardProps {
    post: Arc<Post>,
    width: f32,
}

fn card(post: &Arc<Post>, width: f32) -> Element {
    component_with(
        |fanbox: &Fanbox| fanbox,
        CardProps {
            post: Arc::clone(post),
            width,
        },
        |fanbox: &Fanbox, props: &CardProps| post_card(fanbox, &props.post, props.width),
    )
}

pub(crate) fn view(fanbox: &Fanbox, feed: Feed, title: Label) -> Element {
    framed(fanbox, title, posts(fanbox, feed, None))
}

pub(crate) fn posts(fanbox: &Fanbox, feed: Feed, head: Option<Element>) -> Element {
    let width = content_width(fanbox);
    let columns = (((width + GAP) / (LEAST_CARD + GAP)).floor() as usize).max(1);
    let tile = (width - GAP * (columns as f32 - 1.0)) / columns as f32;
    let posts = fanbox.here().feeds.posts(&feed);
    let mut lines = Vec::new();
    if head.is_some() {
        lines.push(Line::Head);
    }
    match posts {
        None => lines.push(Line::Loading),
        Some(posts) => {
            lines.extend(
                posts
                    .items
                    .chunks(columns)
                    .map(|chunk| Line::Cards(chunk.to_vec())),
            );
            lines.push(
                match (&posts.error, posts.loading, posts.items.is_empty()) {
                    (Some(error), false, first) => Line::Failed(error.clone(), first),
                    (_, true, _) => Line::Loading,
                    (None, false, true) => Line::Empty,
                    (None, false, false) if posts.next.is_none() => Line::End,
                    (None, false, false) => Line::Loading,
                },
            );
        }
    }
    let names: Rc<[u64]> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| match line {
            Line::Head => HEAD,
            Line::Cards(posts) => posts
                .first()
                .map_or(index as u64, |post| hash_of(&post.id.0)),
            _ => TAIL,
        })
        .collect();
    let count = lines.len();
    let head = RefCell::new(head);
    let grown = feed.clone();
    let retried = feed.clone();
    let place = posts.map(|posts| posts.place.clone());
    let list = lazy_column(count, move |slot| match &lines[slot.index] {
        Line::Head => head.borrow_mut().take().unwrap_or_else(Element::empty),
        Line::Cards(posts) => row_of(
            posts
                .iter()
                .map(|post| card(post, tile))
                .collect::<Vec<_>>(),
        )
        .gap(GAP)
        .align_items(Align::Start)
        .fill_width()
        .any(),
        Line::Loading => container(spinner())
            .center()
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any(),
        Line::End => spacer().height(Space::WIDE.px()).any(),
        Line::Empty => status_page(MaterialSymbol::INBOX, tr!("fanbox.feed.empty"))
            .fill_width()
            .any(),
        Line::Failed(error, first) => {
            let first = *first;
            let retried = retried.clone();
            column! {
                text(error.clone()).caption().danger().align(TextAlign::Center).fill_width();
                button(text(tr!("fanbox.retry")))
                    .secondary()
                    .on_press(move |fanbox: &mut Fanbox| match first {
                        true => fanbox.retry_posts(retried.clone()),
                        false => fanbox.grow(retried.clone()),
                    });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any()
        }
    })
    .estimate(tile * COVER_RATIO + CARD_CAPTION)
    .gap(GAP)
    .padding(Inset::all(PADDING))
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .shows((hash_of(&feed), columns))
    .on_visible(move |fanbox: &mut Fanbox, shown: Range<usize>| {
        skip_view();
        if shown.end + PREFETCH >= count {
            fanbox.grow(grown.clone());
        }
    });
    let list = match &place {
        Some(place) => list.place(place),
        None => list,
    };
    list.fill().any()
}
