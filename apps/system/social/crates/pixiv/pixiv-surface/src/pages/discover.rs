use pixiv_api::{Source, TrendTag, Work};
use rikka_app::prelude::*;
use rikka_widgets::column;

use super::feeds::search_box;
use super::grid::{self, Options};
use super::{framed, works_switch};
use crate::hub::Pixiv;
use crate::nav::Route;
use crate::pictures;
use crate::tiles::{TILE_RADIUS, hidden};
use social_surface::Loadable;

const TREND_GAP: f32 = 12.0;
const LEAST_TREND: f32 = 150.0;
const SHOWN_TRENDS: usize = 24;

pub(crate) fn view(pixiv: &Pixiv, work: Work) -> Element {
    let work = if work == Work::Novel {
        Work::Novel
    } else {
        Work::Illust
    };
    let strip = column! {
        search_box(pixiv);
        works_switch(&[Work::Illust, Work::Novel], work, Route::Discover);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any();
    let head = column! {
        text(tr!("pixiv.discover.trending")).title().bold();
        trends(pixiv, work);
        text(tr!("pixiv.discover.users")).title().bold();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any();
    let body = grid::feed(
        pixiv,
        &Source::SuggestedUsers,
        Some(head),
        Options {
            ranked: false,
            empty: tr!("pixiv.feed.empty"),
        },
    );
    framed(pixiv, tr!("pixiv.nav.discover"), Some(strip), body)
}

fn trends(pixiv: &Pixiv, work: Work) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let tags = match feeds.trends.get(&work) {
        Some(Loadable::Ready(tags)) => tags.clone(),
        Some(Loadable::Failed(error)) => {
            return text(error.clone()).caption().danger().any();
        }
        _ => {
            return container(spinner())
                .center()
                .padding(Inset::all(Space::LOOSE))
                .fill_width()
                .any();
        }
    };
    let width = super::content_width(pixiv);
    let columns = (((width + TREND_GAP) / (LEAST_TREND + TREND_GAP)).floor() as usize).max(2);
    let side = (width - TREND_GAP * (columns as f32 - 1.0)) / columns as f32;
    let rows: Vec<Element> = tags
        .iter()
        .take(SHOWN_TRENDS)
        .collect::<Vec<_>>()
        .chunks(columns)
        .map(|chunk| {
            row_of(
                chunk
                    .iter()
                    .map(|tag| trend(pixiv, tag, side))
                    .collect::<Vec<_>>(),
            )
            .gap(TREND_GAP)
            .any()
        })
        .collect();
    column_of(rows).gap(TREND_GAP).fill_width().any()
}

fn trend(pixiv: &Pixiv, tag: &TrendTag, side: f32) -> Element {
    let veiled = tag
        .illust
        .as_ref()
        .is_some_and(|illust| hidden(pixiv, illust.rating, (0, illust.id.get())));
    let picture = pictures::framed(
        tag.illust
            .as_ref()
            .and_then(|illust| illust.cover())
            .and_then(|cover| cover.thumbnail()),
        side,
        side,
        TILE_RADIUS,
        veiled,
    );
    let shade = container(
        column! {
            text(format!("#{}", tag.tag.name)).label().bold().color(Color::WHITE).no_wrap();
            if let Some(translated) = &tag.tag.translated {
                text(translated.clone()).caption().color(Color::WHITE.with_alpha(0.85)).no_wrap();
            }
        }
        .padding(Inset::all(Space::SNUG))
        .fill_width(),
    )
    .background(Color::BLACK.with_alpha(0.45))
    .pinned(Pin::BottomStart, 0.0, 0.0)
    .width(side);
    let word = tag.tag.name.clone();
    container(column_of([picture, shade.any()]).size(Length::px(side), Length::px(side)))
        .radius(TILE_RADIUS)
        .clip_content()
        .on_press(move |pixiv: &mut Pixiv| pixiv.open_search(word.clone()))
        .any()
}
