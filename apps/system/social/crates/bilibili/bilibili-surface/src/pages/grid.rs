use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use bilibili_api::{Dynamic, Entry, LiveRoom, Source, UserCard, Video};
use rikka_app::prelude::*;
use rikka_ui::hash_of;

use crate::cards::{CAPTION, live_tile, user_row, video_row, video_tile};
use crate::feeds::{Feed, Loading};
use crate::hub::Bili;

pub(crate) const PADDING: f32 = 24.0;
const GAP: f32 = 16.0;
const LEAST_TILE: f32 = 240.0;
const MOST_TILE: f32 = 360.0;
const ROW_THUMB: f32 = 200.0;
const HEAD: u64 = u64::MAX;
const TAIL: u64 = u64::MAX - 1;
const ROWS: u64 = 1 << 62;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Tiles,
    List,
    Ranked,
}

#[derive(Clone)]
enum Line {
    Head,
    Videos(Vec<Video>),
    Rooms(Vec<LiveRoom>),
    Row(usize, Video),
    User(UserCard),
    Dynamic(Arc<Dynamic>),
    Tail(Tail),
}

#[derive(Clone)]
enum Tail {
    Loading,
    End,
    Empty,
    Failed(String),
}

fn columns(width: f32) -> (usize, f32) {
    let columns = (((width + GAP) / (LEAST_TILE + GAP)).floor() as usize).max(1);
    let tile = ((width - GAP * (columns as f32 - 1.0)) / columns as f32).min(MOST_TILE);
    (columns, tile)
}

pub(crate) fn feed(
    bili: &Bili,
    source: &Source,
    mode: Mode,
    head: Option<Element>,
    empty: Label,
) -> Element {
    let width = super::content_width(bili);
    let (columns, tile) = columns(width);
    let feed = bili.here().feeds.feed(source);
    let lines = lines(feed, head.is_some(), columns, mode);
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
    let list = lazy_column(count, move |slot| match &lines[slot.index] {
        Line::Head => head.borrow_mut().take().unwrap_or_else(Element::empty),
        Line::Videos(videos) => row_of(
            videos
                .iter()
                .map(|video| video_cell(video, tile))
                .collect::<Vec<_>>(),
        )
        .gap(GAP)
        .align_items(Align::Start)
        .fill_width()
        .any(),
        Line::Rooms(rooms) => row_of(
            rooms
                .iter()
                .map(|room| live_tile(room, tile))
                .collect::<Vec<_>>(),
        )
        .gap(GAP)
        .align_items(Align::Start)
        .fill_width()
        .any(),
        Line::Row(rank, video) => {
            video_row(video, ROW_THUMB, (mode == Mode::Ranked).then_some(*rank))
        }
        Line::User(user) => component_with(
            |bili: &Bili| bili,
            user.clone(),
            |bili: &Bili, user: &UserCard| user_row(bili, user),
        ),
        Line::Dynamic(dynamic) => component_with(
            |bili: &Bili| bili,
            dynamic.clone(),
            |bili: &Bili, dynamic: &Arc<Dynamic>| super::dynamics::card(bili, dynamic, true),
        ),
        Line::Tail(Tail::Loading) => super::loading(),
        Line::Tail(Tail::End) => spacer().height(Space::WIDE.px()).any(),
        Line::Tail(Tail::Empty) => motion::swap(
            "empty",
            status_page(MaterialSymbol::INBOX, empty.clone()).fill_width(),
        ),
        Line::Tail(Tail::Failed(error)) => {
            let retried = retried.clone();
            super::failed(error.clone(), move |bili: &mut Bili| {
                bili.retry_feed(retried.clone())
            })
        }
    })
    .estimate(match mode {
        Mode::Tiles => tile * 9.0 / 16.0 + CAPTION,
        Mode::List | Mode::Ranked => ROW_THUMB * 9.0 / 16.0,
    })
    .gap(GAP)
    .padding(Inset::all(PADDING))
    .named(move |index| names.get(index).copied().unwrap_or_default())
    .shows((hash_of(source), columns))
    .on_visible(move |bili: &mut Bili, shown: Range<usize>| {
        bili.approach(&grown, shown.end, count)
    });
    let list = match &place {
        Some(place) => list.place(place),
        None => list,
    };
    list.fill().any()
}

fn video_cell(video: &Video, width: f32) -> Element {
    component_with(
        |bili: &Bili| bili,
        (video.clone(), width.to_bits()),
        |_: &Bili, (video, width): &(Video, u32)| video_tile(video, f32::from_bits(*width)),
    )
}

fn name(line: &Line, index: usize) -> u64 {
    match line {
        Line::Head => HEAD,
        Line::Tail(_) => TAIL,
        Line::Videos(videos) => ROWS + videos.first().map_or(index as u64, |video| video.aid.get()),
        Line::Rooms(rooms) => ROWS + rooms.first().map_or(index as u64, |room| room.room.get()),
        Line::Row(_, video) => hash_of(("video", video.aid)),
        Line::User(user) => hash_of(("user", user.owner.mid)),
        Line::Dynamic(dynamic) => hash_of(&dynamic.id),
    }
}

fn lines(feed: Option<&Feed>, headed: bool, columns: usize, mode: Mode) -> Vec<Line> {
    let mut lines = Vec::new();
    if headed {
        lines.push(Line::Head);
    }
    let Some(feed) = feed else {
        lines.push(Line::Tail(Tail::Loading));
        return lines;
    };
    let mut videos: Vec<Video> = Vec::new();
    let mut rooms: Vec<LiveRoom> = Vec::new();
    let flush = |videos: &mut Vec<Video>, rooms: &mut Vec<LiveRoom>, lines: &mut Vec<Line>| {
        for chunk in videos.chunks(columns) {
            lines.push(Line::Videos(chunk.to_vec()));
        }
        for chunk in rooms.chunks(columns) {
            lines.push(Line::Rooms(chunk.to_vec()));
        }
        videos.clear();
        rooms.clear();
    };
    for (index, entry) in feed.entries.iter().enumerate() {
        match entry {
            Entry::Video(video) if mode == Mode::Tiles => videos.push(video.clone()),
            Entry::Video(video) => lines.push(Line::Row(index + 1, video.clone())),
            Entry::Live(room) => rooms.push(room.clone()),
            Entry::User(user) => {
                flush(&mut videos, &mut rooms, &mut lines);
                lines.push(Line::User(user.clone()));
            }
            Entry::Dynamic(dynamic) => {
                flush(&mut videos, &mut rooms, &mut lines);
                lines.push(Line::Dynamic(Arc::new((**dynamic).clone())));
            }
        }
    }
    flush(&mut videos, &mut rooms, &mut lines);
    let tail = match (&feed.error, feed.loading, feed.entries.is_empty()) {
        (Some(error), Loading::Idle, _) => Tail::Failed(error.clone()),
        (_, Loading::First | Loading::More, _) => Tail::Loading,
        (None, Loading::Idle, true) => Tail::Empty,
        (None, Loading::Idle, false) if feed.is_exhausted() => Tail::End,
        (None, Loading::Idle, false) => Tail::Loading,
    };
    lines.push(Line::Tail(tail));
    lines
}
