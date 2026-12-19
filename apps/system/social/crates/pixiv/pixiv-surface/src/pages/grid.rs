use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use pixiv_api::{Entry, Illust, Novel, Source, UserPreview};
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::column;

use crate::feeds::{Feed, Loading};
use crate::hub::Pixiv;
use crate::tiles::{CAPTION, entry_key, illust_tile, novel_row, user_row};

pub(crate) const PADDING: f32 = 24.0;
const GAP: f32 = 16.0;
const LEAST_TILE: f32 = 168.0;
const MOST_TILE: f32 = 260.0;
const STRIP_GAP: f32 = 12.0;
const HEAD: u64 = u64::MAX;
const TAIL: u64 = u64::MAX - 1;
const STRIP: u64 = u64::MAX - 2;
const RANKING_HEADING: u64 = u64::MAX - 3;
const LATEST_HEADING: u64 = u64::MAX - 4;
const ROWS: u64 = 1 << 62;

#[derive(Clone)]
enum Line {
    Head,
    Heading(Label, u64),
    Strip(Vec<Arc<Illust>>),
    Tiles(Vec<(Option<usize>, Arc<Illust>)>),
    Novel(Option<usize>, Arc<Novel>),
    User(Arc<UserPreview>),
    Tail(Tail),
}

#[derive(Clone)]
enum Tail {
    Loading,
    End,
    Empty,
    Failed { error: String, first: bool },
}

pub(crate) struct Layout {
    pub(crate) columns: usize,
    pub(crate) tile: f32,
}

pub(crate) fn layout(width: f32) -> Layout {
    let columns = (((width + GAP) / (LEAST_TILE + GAP)).floor() as usize).max(1);
    let tile = ((width - GAP * (columns as f32 - 1.0)) / columns as f32).min(MOST_TILE);
    Layout { columns, tile }
}

pub(crate) struct Options {
    pub(crate) ranked: bool,
    pub(crate) empty: Label,
}

pub(crate) fn feed(
    pixiv: &Pixiv,
    source: &Source,
    head: Option<Element>,
    options: Options,
) -> Element {
    let width = super::content_width(pixiv);
    let Layout { columns, tile } = layout(width);
    let feed = pixiv.here().feeds.feed(source);
    let lines = lines(feed, head.is_some(), columns, &options);
    let names: Rc<[u64]> = lines
        .iter()
        .enumerate()
        .map(|(index, line)| name(line, index))
        .collect();
    let count = lines.len();
    let head = RefCell::new(head);
    let grown = source.clone();
    let retried = source.clone();
    let place = feed.map(|feed| feed.place.clone());
    let strip_tile = (tile * 0.8).max(LEAST_TILE * 0.8);
    let list = lazy_column(count, move |slot| match &lines[slot.index] {
        Line::Head => head.borrow_mut().take().unwrap_or_else(Element::empty),
        Line::Heading(label, _) => text(label.clone()).title().bold().any(),
        Line::Strip(illusts) => {
            let fits = (((width + STRIP_GAP) / (strip_tile + STRIP_GAP)).floor() as usize).max(1);
            row_of(
                illusts
                    .iter()
                    .take(fits)
                    .enumerate()
                    .map(|(index, illust)| tile_cell(illust, Some(index + 1), strip_tile))
                    .collect::<Vec<_>>(),
            )
            .gap(STRIP_GAP)
            .fill_width()
            .any()
        }
        Line::Tiles(illusts) => row_of(
            illusts
                .iter()
                .map(|(rank, illust)| tile_cell(illust, *rank, tile))
                .collect::<Vec<_>>(),
        )
        .gap(GAP)
        .align_items(Align::Start)
        .fill_width()
        .any(),
        Line::Novel(rank, novel) => component_with(
            |pixiv: &Pixiv| pixiv,
            (Arc::clone(novel), *rank),
            |pixiv: &Pixiv, (novel, rank): &(Arc<Novel>, Option<usize>)| {
                novel_row(pixiv, novel, *rank)
            },
        ),
        Line::User(preview) => component_with(
            |pixiv: &Pixiv| pixiv,
            Arc::clone(preview),
            |pixiv: &Pixiv, preview: &Arc<UserPreview>| user_row(pixiv, preview),
        ),
        Line::Tail(Tail::Loading) => container(spinner())
            .center()
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any(),
        Line::Tail(Tail::End) => spacer().height(Space::WIDE.px()).any(),
        Line::Tail(Tail::Empty) => motion::swap(
            "empty",
            status_page(MaterialSymbol::IMAGE_SEARCH, options.empty.clone()).fill_width(),
        ),
        Line::Tail(Tail::Failed { error, first }) => {
            let retried = retried.clone();
            let first = *first;
            column! {
                text(error.clone()).caption().danger().align(TextAlign::Center).fill_width();
                button(text(tr!("pixiv.retry")))
                    .secondary()
                    .on_press(move |pixiv: &mut Pixiv| match first {
                        true => pixiv.retry_feed(retried.clone()),
                        false => pixiv.retry_more(retried.clone()),
                    });
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any()
        }
    })
    .estimate(tile + CAPTION)
    .gap(GAP)
    .padding(Inset::all(PADDING))
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .shows((hash_of(source), columns))
    .on_visible(move |pixiv: &mut Pixiv, shown: Range<usize>| {
        pixiv.approach(&grown, shown.end, count)
    });
    let list = match &place {
        Some(place) => list.place(place),
        None => list,
    };
    list.fill().any()
}

#[derive(Clone, PartialEq)]
struct TileProps {
    illust: Arc<Illust>,
    rank: Option<usize>,
    width: f32,
}

pub(crate) fn tile_cell(illust: &Arc<Illust>, rank: Option<usize>, width: f32) -> Element {
    component_with(
        |pixiv: &Pixiv| pixiv,
        TileProps {
            illust: Arc::clone(illust),
            rank,
            width,
        },
        |pixiv: &Pixiv, props: &TileProps| {
            illust_tile(pixiv, &props.illust, props.width, props.rank)
        },
    )
}

fn name(line: &Line, index: usize) -> u64 {
    match line {
        Line::Head => HEAD,
        Line::Heading(_, name) => *name,
        Line::Strip(_) => STRIP,
        Line::Tiles(illusts) => {
            ROWS + illusts
                .first()
                .map_or(index as u64, |(_, illust)| illust.id.get())
        }
        Line::Novel(_, novel) => entry_key(&Entry::Novel(Arc::clone(novel))),
        Line::User(preview) => entry_key(&Entry::User(Arc::clone(preview))),
        Line::Tail(_) => TAIL,
    }
}

fn lines(feed: Option<&Feed>, headed: bool, columns: usize, options: &Options) -> Vec<Line> {
    let mut lines = Vec::new();
    if headed {
        lines.push(Line::Head);
    }
    let Some(feed) = feed else {
        lines.push(Line::Tail(Tail::Loading));
        return lines;
    };
    let ranking: Vec<Arc<Illust>> = feed
        .ranking
        .iter()
        .filter_map(|entry| match entry {
            Entry::Illust(illust) => Some(Arc::clone(illust)),
            _ => None,
        })
        .collect();
    if !ranking.is_empty() {
        lines.push(Line::Heading(tr!("pixiv.home.ranking"), RANKING_HEADING));
        lines.push(Line::Strip(ranking));
        lines.push(Line::Heading(tr!("pixiv.home.picked"), LATEST_HEADING));
    }
    let mut pending: Vec<(Option<usize>, Arc<Illust>)> = Vec::new();
    let flush = |pending: &mut Vec<(Option<usize>, Arc<Illust>)>, lines: &mut Vec<Line>| {
        for chunk in pending.chunks(columns) {
            lines.push(Line::Tiles(chunk.to_vec()));
        }
        pending.clear();
    };
    for (index, entry) in feed.entries.iter().enumerate() {
        let rank = options.ranked.then(|| index + 1);
        match entry {
            Entry::Illust(illust) => pending.push((rank, Arc::clone(illust))),
            Entry::Novel(novel) => {
                flush(&mut pending, &mut lines);
                lines.push(Line::Novel(rank, Arc::clone(novel)));
            }
            Entry::User(preview) => {
                flush(&mut pending, &mut lines);
                lines.push(Line::User(Arc::clone(preview)));
            }
        }
    }
    flush(&mut pending, &mut lines);
    let tail = match (&feed.error, feed.loading, feed.entries.is_empty()) {
        (Some(error), Loading::Idle, first) => Tail::Failed {
            error: error.clone(),
            first,
        },
        (_, Loading::First | Loading::More, _) => Tail::Loading,
        (None, Loading::Idle, true) => Tail::Empty,
        (None, Loading::Idle, false) if feed.is_exhausted() => Tail::End,
        (None, Loading::Idle, false) => Tail::Loading,
    };
    lines.push(Line::Tail(tail));
    lines
}
