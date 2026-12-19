use std::sync::Arc;

use pixiv_api::{Address, Entry, Illust, IllustId, IllustKind, Source, Subject, Tag, UserId, Work};
use pixiv_client::Pages;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::comments;
use super::grid::{layout, tile_cell};
use crate::hub::Pixiv;
use crate::nav::{Route, UserTab};
use crate::rich::rich;
use crate::tiles::{ai_chip, follow_button, hidden, rating_chip};
use crate::{brand, format, pictures};
use social_surface::Loadable;

const MOST_PICTURE: f32 = 980.0;
const FIRST_PAGES: usize = 3;
const FACE: f32 = 44.0;
const SHOWN_WORKS: usize = 6;
const GAP: f32 = 16.0;
const TEXT: f32 = 15.0;

pub(crate) fn view(pixiv: &Pixiv, id: IllustId) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let Some(illust) = feeds.find_illust(id) else {
        let body = match feeds.illusts.get(&id) {
            Some(Loadable::Failed(error)) => status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .action(
                    button(text(tr!("pixiv.retry")))
                        .secondary()
                        .on_press(Pixiv::refresh_top),
                )
                .fill()
                .any(),
            _ => container(spinner()).center().fill().any(),
        };
        return super::framed(
            pixiv,
            tr!("pixiv.work.title"),
            None,
            motion::swap("waiting", body),
        );
    };
    let width = super::content_width(pixiv).min(MOST_PICTURE);
    let related = Source::Related(id);
    let grown = related.clone();
    let body = scrollable(
        container(
            column! {
                pages(pixiv, &illust, width);
                details(&illust);
                author(pixiv, &illust, width);
                comments::section(pixiv, Subject::Illust(id), illust.comments);
                related_works(pixiv, &related, width);
            }
            .gap(Space::LOOSE)
            .width(width),
        )
        .align_x(Align::Center)
        .padding(Inset::all(Space::LOOSE))
        .fill_width(),
    )
    .place(&pixiv.here().page_place)
    .shows(id)
    .on_approach_end(move |pixiv: &mut Pixiv| pixiv.grow(&grown))
    .fill()
    .any();
    super::framed(pixiv, illust.title.clone(), None, body)
}

fn pages(pixiv: &Pixiv, illust: &Arc<Illust>, width: f32) -> Element {
    let veiled = hidden(pixiv, illust.rating, (0, illust.id.get()));
    let height = width / illust.aspect();
    if veiled {
        let key = (0, illust.id.get());
        return container(
            column! {
                pictures::framed(
                    illust.cover().and_then(|cover| cover.shown()),
                    width,
                    height.min(width * 1.4),
                    8.0,
                    true,
                );
                container(
                    column! {
                        icon(MaterialSymbol::VISIBILITY_OFF).extent(Length::px(36.0)).color(Color::WHITE);
                        rating_chip(illust.rating);
                        text(tr!("pixiv.work.reveal")).label().color(Color::WHITE);
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center),
                )
                .center()
                .size(Length::px(width), Length::px(height.min(width * 1.4)))
                .position(0.0, 0.0);
            },
        )
        .on_press(move |pixiv: &mut Pixiv| pixiv.reveal(key))
        .any();
    }
    if illust.kind == IllustKind::Ugoira {
        return animation(pixiv, illust, width, height);
    }
    let expanded = pixiv.here().pages.contains(&illust.id);
    let shown = match expanded {
        true => illust.pages.len(),
        false => illust.pages.len().min(FIRST_PAGES),
    };
    let mut items: Vec<Element> = illust
        .pages
        .iter()
        .take(shown)
        .enumerate()
        .map(|(index, page)| {
            let opened = Arc::clone(illust);
            container(pictures::shown(
                page.shown(),
                width,
                (illust.width, illust.height),
            ))
            .radius(8.0)
            .clip_content()
            .on_press(move |pixiv: &mut Pixiv| {
                pixiv.here_mut().viewer.open(Arc::clone(&opened), index)
            })
            .tooltip(tr!("pixiv.viewer.open"))
            .any()
        })
        .collect();
    if shown < illust.pages.len() {
        let id = illust.id;
        items.push(
            button(text(tr!(
                "pixiv.work.show-all",
                count = illust.pages.len() as i64
            )))
            .secondary()
            .on_press(move |pixiv: &mut Pixiv| {
                pixiv.here_mut().pages.insert(id);
            })
            .fill_width()
            .any(),
        );
    }
    column_of(items).gap(Space::SNUG).fill_width().any()
}

fn animation(pixiv: &Pixiv, illust: &Arc<Illust>, width: f32, height: f32) -> Element {
    let viewer = &pixiv.here().viewer;
    let feeds = pixiv.here().feeds.seen();
    let frame = viewer.frame_of(illust.id);
    let still = feeds
        .animations
        .ready(&illust.id)
        .zip(frame)
        .and_then(|(animation, frame)| animation.frames.get(frame))
        .map(|still| still.picture.clone());
    let picture = match still {
        Some(bytes) => image(bytes)
            .fit(ImageFit::Contain)
            .size(Length::px(width), Length::px(height))
            .any(),
        None => pictures::shown(
            illust.cover().and_then(|cover| cover.shown()),
            width,
            (illust.width, illust.height),
        ),
    };
    let waiting = match feeds.animations.get(&illust.id) {
        Some(Loadable::Loading) | None => Some(
            container(spinner())
                .center()
                .size(Length::px(width), Length::px(height))
                .position(0.0, 0.0)
                .any(),
        ),
        Some(Loadable::Failed(error)) => Some(
            container(text(error.clone()).caption().color(Color::WHITE))
                .padding(Inset::all(Space::SNUG))
                .background(Color::BLACK.with_alpha(0.6))
                .pinned(Pin::BottomStart, Space::SNUG.px(), Space::SNUG.px())
                .any(),
        ),
        Some(Loadable::Ready(_)) => None,
    };
    let paused = viewer.is_paused();
    let control = frame.is_some().then(|| {
        button(
            icon(if paused {
                MaterialSymbol::PLAY_ARROW
            } else {
                MaterialSymbol::PAUSE
            })
            .extent(Length::px(22.0))
            .color(Color::WHITE),
        )
        .icon_only()
        .ghost()
        .on_press(|viewer: &mut crate::viewer::Viewer| viewer.toggle_pause())
        .tooltip(if paused {
            tr!("pixiv.ugoira.play")
        } else {
            tr!("pixiv.ugoira.pause")
        })
        .pinned(Pin::BottomEnd, Space::SNUG.px(), Space::SNUG.px())
        .any()
    });
    let mut layers = vec![picture];
    layers.extend(waiting);
    layers.extend(control);
    container(column_of(layers).size(Length::px(width), Length::px(height)))
        .radius(8.0)
        .clip_content()
        .background(palette().surface_variant)
        .any()
}

fn tag_chip(tag: &Tag) -> Element {
    let word = tag.name.clone();
    container(
        row! {
            text(format!("#{}", tag.name)).label().color(brand::accent()).no_wrap();
            if let Some(translated) = &tag.translated {
                text(translated.clone()).caption().muted().no_wrap();
            }
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center),
    )
    .padding(Inset::xy(Space::SNUG, Space::HAIR))
    .radius(Corner::Control)
    .on_press(move |pixiv: &mut Pixiv| pixiv.open_search(word.clone()))
    .any()
}

pub(crate) fn tags(tags: &[Tag]) -> Element {
    row_of(tags.iter().map(tag_chip).collect::<Vec<_>>())
        .gap(Space::TIGHT)
        .wrap_items()
        .fill_width()
        .any()
}

pub(crate) fn stat(symbol: MaterialSymbol, value: u64, key: impl std::hash::Hash) -> Element {
    row! {
        icon(symbol).extent(Length::px(16.0)).color(palette().text_muted);
        motion::roll(key, text(rikka_format::format_count(value)).caption().muted().tabular());
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
    .any()
}

pub(crate) fn share_menu(url: String) -> Element {
    menu_button(
        icon(MaterialSymbol::SHARE).extent(Length::px(20.0)),
        move || {
            let copied = url.clone();
            let opened = url.clone();
            vec![
                menu_item(tr!("pixiv.share.copy"))
                    .icon(MaterialSymbol::LINK)
                    .on_press(move |pixiv: &mut Pixiv| pixiv.copy_link(copied.clone())),
                menu_item(tr!("pixiv.share.browser"))
                    .icon(MaterialSymbol::OPEN_IN_NEW)
                    .on_press(move |pixiv: &mut Pixiv| pixiv.open_in_browser(opened.clone())),
            ]
        },
    )
    .ghost()
    .icon_only()
    .indicator(false)
    .tooltip(tr!("pixiv.share.title"))
    .any()
}

pub(crate) fn bookmark_buttons(subject: Subject, bookmarked: bool) -> Element {
    let face = row! {
        motion::mark(
            bookmarked,
            match bookmarked {
                true => icon(MaterialSymbol::FAVORITE).extent(Length::px(20.0)).filled().color(brand::bookmark()),
                false => icon(MaterialSymbol::FAVORITE).extent(Length::px(20.0)),
            },
        );
        text(match bookmarked {
            true => tr!("pixiv.bookmark.done"),
            false => tr!("pixiv.bookmark.add"),
        })
        .label()
        .semibold();
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center);
    let main =
        button(face).on_press(move |pixiv: &mut Pixiv| pixiv.toggle_bookmark(subject, !bookmarked));
    let main = match bookmarked {
        true => main.secondary(),
        false => main.primary(),
    };
    row! {
        main;
        button(icon(MaterialSymbol::TUNE).extent(Length::px(18.0)))
            .ghost()
            .icon_only()
            .on_press(move |pixiv: &mut Pixiv| pixiv.open_marking(subject))
            .tooltip(tr!("pixiv.bookmark.edit"));
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .any()
}

fn details(illust: &Arc<Illust>) -> Element {
    let subject = Subject::Illust(illust.id);
    let mut chips: Vec<Element> = Vec::new();
    chips.extend(rating_chip(illust.rating));
    chips.extend(ai_chip(illust.ai));
    let saved = Arc::clone(illust);
    let all = Arc::clone(illust);
    let save = match illust.kind {
        IllustKind::Ugoira => button(icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(move |pixiv: &mut Pixiv| pixiv.save(Arc::clone(&saved), Pages::All))
            .tooltip(tr!("pixiv.save.gif"))
            .any(),
        _ if illust.pages.len() > 1 => menu_button(
            icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)),
            move || {
                let first = Arc::clone(&all);
                let every = Arc::clone(&all);
                vec![
                    menu_item(tr!("pixiv.save.first")).on_press(move |pixiv: &mut Pixiv| {
                        pixiv.save(Arc::clone(&first), Pages::One(0))
                    }),
                    menu_item(tr!("pixiv.save.all", count = every.pages.len() as i64)).on_press(
                        move |pixiv: &mut Pixiv| pixiv.save(Arc::clone(&every), Pages::All),
                    ),
                ]
            },
        )
        .ghost()
        .icon_only()
        .indicator(false)
        .tooltip(tr!("pixiv.save.title"))
        .any(),
        _ => button(icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(move |pixiv: &mut Pixiv| pixiv.save(Arc::clone(&saved), Pages::All))
            .tooltip(tr!("pixiv.save.title"))
            .any(),
    };
    let series = illust.series.clone().map(|series| {
        let user = illust.user.id;
        container(
            row! {
                icon(MaterialSymbol::AUTO_STORIES).extent(Length::px(18.0)).color(brand::accent());
                text(series.title.clone()).label().color(brand::accent()).no_wrap();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
        )
        .on_press(move |pixiv: &mut Pixiv| {
            pixiv.open(Route::IllustSeries {
                user,
                series: series.id,
            })
        })
    });
    let id = illust.id.get();
    column! {
        row! {
            bookmark_buttons(subject, illust.bookmarked);
            spacer().grow(1.0);
            save;
            share_menu(Address::Illust(illust.id).url());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        if !chips.is_empty() {
            row_of(chips).gap(Space::TIGHT);
        }
        text(illust.title.clone()).display().bold();
        series;
        if !illust.caption.is_empty() {
            rich(&illust.caption, TEXT, ("caption", id));
        }
        tags(&illust.tags);
        row! {
            stat(MaterialSymbol::VISIBILITY, illust.views, ("views", id));
            stat(MaterialSymbol::FAVORITE, illust.bookmarks, ("bookmarks", id));
            stat(MaterialSymbol::CHAT_BUBBLE, illust.comments, ("comments", id));
            text(format::moment(illust.created)).caption().muted();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .wrap_items();
        if !illust.tools.is_empty() {
            text(illust.tools.join(" · ")).caption().muted();
        }
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn author(pixiv: &Pixiv, illust: &Arc<Illust>, width: f32) -> Element {
    let user = pixiv
        .here()
        .feeds
        .seen()
        .profiles
        .ready(&illust.user.id)
        .map_or_else(|| illust.user.clone(), |profile| profile.user.clone());
    let opened = user.id;
    let works = Source::UserWorks {
        user: user.id,
        work: Work::Illust,
    };
    let tiles: Vec<Element> = pixiv
        .here()
        .feeds
        .feed(&works)
        .map(|feed| {
            feed.entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Illust(other) if other.id != illust.id => Some(other),
                    _ => None,
                })
                .take(SHOWN_WORKS)
                .map(|other| tile_cell(other, None, (width - GAP * 5.0) / SHOWN_WORKS as f32))
                .collect()
        })
        .unwrap_or_default();
    let mine = Some(user.id) == pixiv.me_id();
    column! {
        row! {
            container(
                row! {
                    pictures::face(user.avatar.as_deref(), &user.name, FACE);
                    column! {
                        text(user.name.clone()).label().bold().no_wrap();
                        text(format!("@{}", user.account)).caption().muted().no_wrap();
                    }
                    .min_width(0.0);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .on_press(move |pixiv: &mut Pixiv| open_user(pixiv, opened))
            .grow(1.0);
            if !mine {
                follow_button(user.id, user.followed);
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
        if !tiles.is_empty() {
            row_of(tiles).gap(GAP).fill_width();
        }
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::NORMAL))
    .fill_width()
    .any()
}

fn open_user(pixiv: &mut Pixiv, user: UserId) {
    pixiv.open(Route::User {
        user,
        tab: UserTab::Illusts,
    });
}

fn related_works(pixiv: &Pixiv, source: &Source, width: f32) -> Element {
    let feed = pixiv.here().feeds.feed(source);
    let shape = layout(width);
    let entries: Vec<Arc<Illust>> = feed
        .map(|feed| {
            feed.entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Illust(illust) => Some(Arc::clone(illust)),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let rows: Vec<Element> = entries
        .chunks(shape.columns)
        .map(|chunk| {
            row_of(
                chunk
                    .iter()
                    .map(|illust| tile_cell(illust, None, shape.tile))
                    .collect::<Vec<_>>(),
            )
            .gap(GAP)
            .any()
        })
        .collect();
    let loading = feed.is_none_or(|feed| !feed.is_exhausted());
    column! {
        text(tr!("pixiv.work.related")).title().bold();
        column_of(rows).gap(GAP).fill_width();
        if loading {
            container(spinner()).center().padding(Inset::all(Space::LOOSE)).fill_width();
        }
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
