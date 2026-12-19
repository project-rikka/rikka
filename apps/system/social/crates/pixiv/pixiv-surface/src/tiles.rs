use std::sync::Arc;

use pixiv_api::{
    AiType, Entry, Illust, IllustKind, Novel, Rating, Subject, UserPreview, Visibility,
};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Pixiv;
use crate::nav::{Route, UserTab};
use crate::{brand, pictures};

pub(crate) const TILE_RADIUS: f32 = 8.0;
pub(crate) const CAPTION: f32 = 52.0;
const FACE: f32 = 20.0;
const MARK: f32 = 6.0;
const HEART: f32 = 34.0;
const NOVEL_COVER: (f32, f32) = (84.0, 118.0);
const PREVIEW: f32 = 96.0;
const LIST_FACE: f32 = 48.0;

pub(crate) fn hidden(pixiv: &Pixiv, rating: Rating, key: (u8, u64)) -> bool {
    rating.is_adult() && !pixiv.is_revealed(key)
}

fn label_chip(label: impl Into<Label>, tint: Color) -> Element {
    container(
        text(label.into())
            .caption()
            .bold()
            .color(Color::WHITE)
            .no_wrap(),
    )
    .padding(Inset::xy(Space::TIGHT, Space::HAIR))
    .background(tint)
    .radius(Corner::Control)
    .any()
}

pub(crate) fn rating_chip(rating: Rating) -> Option<Element> {
    match rating {
        Rating::General => None,
        Rating::R18 => Some(label_chip("R-18", brand::rating(rating))),
        Rating::R18G => Some(label_chip("R-18G", brand::rating(rating))),
    }
}

pub(crate) fn ai_chip(ai: AiType) -> Option<Element> {
    (ai == AiType::Generated)
        .then(|| label_chip(tr!("pixiv.work.ai"), Color::BLACK.with_alpha(0.6)))
}

pub(crate) fn heart(subject: Subject, bookmarked: bool, size: f32) -> Element {
    let glyph = icon(MaterialSymbol::FAVORITE).extent(Length::px(size * 0.62));
    let glyph = match bookmarked {
        true => glyph.filled().color(brand::bookmark()),
        false => glyph.color(Color::WHITE),
    };
    button(motion::mark(bookmarked, glyph))
        .icon_only()
        .ghost()
        .small()
        .on_press(move |pixiv: &mut Pixiv| pixiv.toggle_bookmark(subject, !bookmarked))
        .tooltip(match bookmarked {
            true => tr!("pixiv.bookmark.remove"),
            false => tr!("pixiv.bookmark.add"),
        })
        .any()
}

fn veil(width: f32, height: f32, rating: Rating) -> Element {
    container(
        column! {
            icon(MaterialSymbol::VISIBILITY_OFF).extent(Length::px(24.0)).color(Color::WHITE);
            rating_chip(rating);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .center()
    .size(Length::px(width), Length::px(height))
    .position(0.0, 0.0)
    .tooltip(tr!("pixiv.work.reveal"))
    .any()
}

pub(crate) fn illust_tile(
    pixiv: &Pixiv,
    illust: &Arc<Illust>,
    width: f32,
    rank: Option<usize>,
) -> Element {
    let key = (0, illust.id.get());
    let veiled = hidden(pixiv, illust.rating, key);
    let mut layers = vec![pictures::framed(
        illust.cover().and_then(|cover| cover.thumbnail()),
        width,
        width,
        TILE_RADIUS,
        veiled,
    )];
    if veiled {
        layers.push(veil(width, width, illust.rating));
    }
    let mut marks: Vec<Element> = Vec::new();
    if let Some(rank) = rank {
        marks.push(
            container(
                text(rank.to_string())
                    .label()
                    .bold()
                    .color(Color::WHITE)
                    .tabular(),
            )
            .center()
            .background(brand::medal(rank))
            .radius(Corner::Control)
            .min_width(28.0)
            .padding(Inset::xy(Space::TIGHT, Space::HAIR))
            .any(),
        );
    }
    if !veiled {
        marks.extend(rating_chip(illust.rating));
    }
    marks.extend(ai_chip(illust.ai));
    if !marks.is_empty() {
        layers.push(
            row_of(marks)
                .gap(Space::HAIR)
                .pinned(Pin::TopStart, MARK, MARK)
                .any(),
        );
    }
    let corner = match illust.kind {
        IllustKind::Ugoira => Some(row! {
            icon(MaterialSymbol::PLAY_CIRCLE).extent(Length::px(14.0)).color(Color::WHITE);
        }),
        _ if illust.pages.len() > 1 => Some(row! {
            icon(MaterialSymbol::COLLECTIONS).extent(Length::px(14.0)).color(Color::WHITE);
            text(illust.pages.len().to_string()).caption().bold().color(Color::WHITE).tabular();
        }),
        _ => None,
    };
    if let Some(corner) = corner {
        layers.push(
            container(corner.gap(Space::HAIR).align_items(Align::Center))
                .padding(Inset::xy(Space::TIGHT, Space::HAIR))
                .background(Color::BLACK.with_alpha(0.55))
                .radius(Corner::Control)
                .pinned(Pin::TopEnd, MARK, MARK)
                .any(),
        );
    }
    layers.push(
        container(heart(Subject::Illust(illust.id), illust.bookmarked, HEART))
            .pinned(Pin::BottomEnd, Space::HAIR.px(), Space::HAIR.px())
            .any(),
    );
    let opened = illust.id;
    let picture = container(column_of(layers).size(Length::px(width), Length::px(width)))
        .radius(TILE_RADIUS)
        .on_press(move |pixiv: &mut Pixiv| match veiled {
            true => pixiv.reveal(key),
            false => pixiv.open(Route::Illust(opened)),
        });
    let user = illust.user.clone();
    let title = illust.title.clone();
    let author = container(
        row! {
            pictures::face(user.avatar.as_deref(), &user.name, FACE);
            text(user.name.clone()).caption().muted().no_wrap().shrink(1.0).min_width(0.0);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .on_press(move |pixiv: &mut Pixiv| {
        pixiv.open(Route::User {
            user: user.id,
            tab: UserTab::Illusts,
        })
    });
    column! {
        picture;
        column! {
            text(title).label().semibold().no_wrap();
            author;
        }
        .gap(Space::HAIR)
        .height(CAPTION)
        .padding(Inset::xy(Space::HAIR, Space::TIGHT))
        .fill_width();
    }
    .width(width)
    .any()
}

pub(crate) fn novel_row(pixiv: &Pixiv, novel: &Arc<Novel>, rank: Option<usize>) -> Element {
    let key = (1, novel.id.get());
    let veiled = hidden(pixiv, novel.rating, key);
    let (width, height) = NOVEL_COVER;
    let mut cover = vec![pictures::framed(
        novel.cover.shown().or(novel.cover.thumbnail()),
        width,
        height,
        TILE_RADIUS,
        veiled,
    )];
    if veiled {
        cover.push(veil(width, height, novel.rating));
    }
    if let Some(rank) = rank {
        cover.push(
            container(
                text(rank.to_string())
                    .caption()
                    .bold()
                    .color(Color::WHITE)
                    .tabular(),
            )
            .center()
            .background(brand::medal(rank))
            .radius(Corner::Control)
            .min_width(24.0)
            .pinned(Pin::TopStart, MARK, MARK)
            .any(),
        );
    }
    let mut chips: Vec<Element> = Vec::new();
    if !veiled {
        chips.extend(rating_chip(novel.rating));
    }
    chips.extend(ai_chip(novel.ai));
    if novel.original {
        chips.push(label_chip(tr!("pixiv.work.original"), brand::accent()));
    }
    let tags = novel
        .tags
        .iter()
        .map(|tag| format!("#{}", tag.name))
        .collect::<Vec<_>>()
        .join(" ");
    let user = novel.user.clone();
    let series = novel.series.clone();
    let opened = novel.id;
    let stats = tr!(
        "pixiv.novel.stats",
        characters = &rikka_format::format_count(u64::from(novel.characters)),
        bookmarks = &rikka_format::format_count(novel.bookmarks)
    );
    let body = row! {
        column_of(cover).size(Length::px(width), Length::px(height));
        column! {
            if !chips.is_empty() {
                row_of(chips).gap(Space::HAIR);
            }
            if let Some(series) = series {
                text(series.title).caption().color(brand::accent()).no_wrap();
            }
            text(novel.title.clone()).label().bold().no_wrap();
            text(user.name.clone()).caption().muted().no_wrap();
            text(tags).caption().muted().no_wrap();
            text(stats).caption().muted().no_wrap();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        heart(Subject::Novel(novel.id), novel.bookmarked, HEART);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width();
    container(body)
        .radius(Corner::Panel)
        .on_press(move |pixiv: &mut Pixiv| match veiled {
            true => pixiv.reveal(key),
            false => pixiv.open(Route::Novel(opened)),
        })
        .fill_width()
        .any()
}

pub(crate) fn follow_button(user: pixiv_api::UserId, followed: bool) -> Element {
    let face = match followed {
        true => button(text(tr!("pixiv.user.following")))
            .secondary()
            .small(),
        false => button(text(tr!("pixiv.user.follow"))).primary().small(),
    };
    menu_button(motion::swap(followed, face.any()), move || match followed {
        true => vec![
            menu_item(tr!("pixiv.user.unfollow"))
                .icon(MaterialSymbol::PERSON_REMOVE)
                .on_press(move |pixiv: &mut Pixiv| pixiv.follow(user, false, Visibility::Public)),
        ],
        false => vec![
            menu_item(tr!("pixiv.user.follow-public"))
                .icon(MaterialSymbol::PERSON_ADD)
                .on_press(move |pixiv: &mut Pixiv| pixiv.follow(user, true, Visibility::Public)),
            menu_item(tr!("pixiv.user.follow-private"))
                .icon(MaterialSymbol::LOCK)
                .on_press(move |pixiv: &mut Pixiv| pixiv.follow(user, true, Visibility::Private)),
        ],
    })
    .ghost()
    .indicator(false)
    .any()
}

pub(crate) fn user_row(pixiv: &Pixiv, preview: &Arc<UserPreview>) -> Element {
    let user = preview.user.clone();
    let opened = user.id;
    let works: Vec<Element> = preview
        .illusts
        .iter()
        .take(3)
        .map(|illust| {
            let veiled = hidden(pixiv, illust.rating, (0, illust.id.get()));
            let id = illust.id;
            container(pictures::framed(
                illust.cover().and_then(|cover| cover.thumbnail()),
                PREVIEW,
                PREVIEW,
                TILE_RADIUS,
                veiled,
            ))
            .on_press(move |pixiv: &mut Pixiv| pixiv.open(Route::Illust(id)))
            .any()
        })
        .collect();
    let head = row! {
        pictures::face(user.avatar.as_deref(), &user.name, LIST_FACE);
        column! {
            text(user.name.clone()).label().bold().no_wrap();
            text(format!("@{}", user.account)).caption().muted().no_wrap();
        }
        .grow(1.0)
        .min_width(0.0);
        follow_button(user.id, user.followed);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    container(
        column! {
            head;
            if !works.is_empty() {
                row_of(works).gap(Space::TIGHT);
            }
        }
        .gap(Space::SNUG)
        .padding(Inset::all(Space::NORMAL))
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |pixiv: &mut Pixiv| {
        pixiv.open(Route::User {
            user: opened,
            tab: UserTab::Illusts,
        })
    })
    .fill_width()
    .any()
}

pub(crate) fn entry_key(entry: &Entry) -> u64 {
    let (kind, id) = entry.key();
    (u64::from(kind) << 60) | id
}
