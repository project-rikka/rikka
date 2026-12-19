use std::ops::Range;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use youtube_api::{Entry, Item, Shelf, Video};

use crate::cards::{SHORT_TILE, TILE, short_tile, tile, video_row};
use crate::feeds::{FeedKey, Listing, Status};
use crate::tube::Tube;

pub(crate) const PADDING: f32 = 24.0;
const GAP: f32 = 16.0;
const ROW_GAP: f32 = 40.0;
const LEAST_TILE: f32 = 260.0;
const SHELF_SHORTS: usize = 12;

#[derive(Clone)]
enum Line {
    Tiles(Vec<Item>),
    Shelf(Shelf),
    Heading(String),
    Video(Video),
    More,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Grid {
    Tiles,
    List,
}

pub(crate) fn feed(
    tube: &Tube,
    key: &FeedKey,
    listing: &Listing,
    grid: Grid,
    head: Option<Element>,
) -> Element {
    let width = super::content_width(tube);
    let columns = (((width + GAP) / (TILE + GAP)).floor() as usize).max(1);
    let columns = match (width - GAP * (columns as f32 - 1.0)) / columns as f32 >= LEAST_TILE {
        true => columns,
        false => (columns - 1).max(1),
    };
    let tile_width = (width - GAP * (columns as f32 - 1.0)) / columns as f32;
    let mut lines = Vec::new();
    let mut pending: Vec<Item> = Vec::new();
    let flush = |pending: &mut Vec<Item>, lines: &mut Vec<Line>| {
        if pending.is_empty() {
            return;
        }
        match grid {
            Grid::Tiles => {
                for chunk in pending.chunks(columns) {
                    lines.push(Line::Tiles(chunk.to_vec()));
                }
            }
            Grid::List => {
                for item in pending.iter() {
                    match item {
                        Item::Video(video) => lines.push(Line::Video(video.clone())),
                        other => lines.push(Line::Tiles(vec![other.clone()])),
                    }
                }
            }
        }
        pending.clear();
    };
    for entry in &listing.entries {
        match entry {
            Entry::Item(Item::Video(video)) if video.is_short() && grid == Grid::Tiles => {
                pending.push(Item::Video(video.clone()));
            }
            Entry::Item(item) => pending.push(item.clone()),
            Entry::Shelf(shelf) if shelf.is_shorts() => {
                flush(&mut pending, &mut lines);
                lines.push(Line::Shelf(shelf.clone()));
            }
            Entry::Shelf(shelf) => {
                flush(&mut pending, &mut lines);
                if !shelf.title.is_empty() {
                    lines.push(Line::Heading(shelf.title.clone()));
                }
                pending.extend(shelf.items.iter().cloned());
                flush(&mut pending, &mut lines);
            }
        }
    }
    flush(&mut pending, &mut lines);
    if listing.continuation.is_some() || listing.status == Status::More {
        lines.push(Line::More);
    }
    let headed = head.is_some();
    let offset = usize::from(headed);
    let count = lines.len() + offset;
    let head = std::cell::RefCell::new(head);
    let grown = key.clone();
    lazy_column(count, move |slot| {
        if headed && slot.index == 0 {
            return head.borrow_mut().take().unwrap_or_else(Element::empty);
        }
        match &lines[slot.index - offset] {
            Line::Tiles(items) => row_of(
                items
                    .iter()
                    .map(|item| tile(item, tile_width))
                    .collect::<Vec<_>>(),
            )
            .gap(GAP)
            .align_items(Align::Start)
            .fill_width()
            .any(),
            Line::Shelf(shelf) => shorts_shelf(shelf, width),
            Line::Heading(title) => text(title.clone()).heading().bold().any(),
            Line::Video(video) => video_row(video, crate::cards::RESULT_THUMB, true, None),
            Line::More => container(spinner())
                .center()
                .padding(Inset::all(Space::LOOSE))
                .fill_width()
                .any(),
        }
    })
    .estimate(match grid {
        Grid::Tiles => tile_width * 9.0 / 16.0 + 110.0,
        Grid::List => crate::cards::RESULT_THUMB * 9.0 / 16.0,
    })
    .gap(match grid {
        Grid::Tiles => ROW_GAP,
        Grid::List => GAP,
    })
    .padding(Inset::all(PADDING))
    .place(&tube.here().page_place)
    .shows((key, (grid == Grid::Tiles).then_some(columns)))
    .on_visible(move |tube: &mut Tube, shown: Range<usize>| {
        if shown.end + 2 >= count {
            tube.grow(&grown);
        } else {
            skip_view();
        }
    })
    .fill()
    .any()
}

fn shorts_shelf(shelf: &Shelf, width: f32) -> Element {
    let fits = (((width + GAP) / (SHORT_TILE + GAP)).floor() as usize).clamp(1, SHELF_SHORTS);
    let tile = (width - GAP * (fits as f32 - 1.0)) / fits as f32;
    let videos: Vec<Element> = shelf
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Video(video) => Some(short_tile(video, tile)),
            _ => None,
        })
        .take(fits)
        .collect();
    let title = match shelf.title.is_empty() {
        true => tr!("youtube.nav.shorts"),
        false => Label::from(shelf.title.clone()),
    };
    column! {
        row! {
            icon(MaterialSymbol::SMART_DISPLAY).extent(Length::px(24.0)).color(palette().danger);
            text(title).heading().bold();
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center);
        container(row_of(videos).gap(GAP).align_items(Align::Start))
            .clip_content()
            .fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
