use bilibili_api::{Dynamic, DynamicBody, Image, Source};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::Loadable;

use super::grid::{self, Mode};
use crate::cards::video_row;
use crate::hub::Bili;
use crate::nav::Route;
use crate::{brand, pictures, wording};

const FACE: f32 = 40.0;
const PICTURE_ROW: f32 = 480.0;
const MOST_PICTURES: usize = 9;
const POST_LIMIT: usize = 2000;
const VIDEO_THUMB: f32 = 220.0;

pub(crate) fn feed(bili: &Bili) -> Element {
    let head = composer(bili);
    let body = grid::feed(
        bili,
        &Source::Dynamics,
        Mode::List,
        Some(head),
        tr!("bilibili.dynamics.empty"),
    );
    super::framed(bili, tr!("bilibili.nav.dynamics"), None, None, body)
}

fn composer(bili: &Bili) -> Element {
    let me = bili.me().cloned();
    let content = row! {
        me.map(|me| pictures::face(&me.face, &me.name, FACE));
        text_field(&bili.here().post_draft)
            .placeholder(tr!("bilibili.dynamics.placeholder"))
            .max_len(POST_LIMIT)
            .on_submit(|bili: &mut Bili| bili.post_dynamic(None))
            .grow(1.0);
        button(text(tr!("bilibili.dynamics.post")))
            .primary()
            .on_press(|bili: &mut Bili| bili.post_dynamic(None));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width();
    super::panel(content, Space::NORMAL).fill_width().any()
}

pub(crate) fn detail(bili: &Bili, id: &str) -> Element {
    let shown = bili
        .here()
        .feeds
        .seen()
        .dynamics
        .get(&id.to_owned())
        .cloned();
    let body = match shown {
        Some(Loadable::Ready(dynamic)) => {
            let comments = dynamic
                .thread
                .map(|thread| super::comments::section(bili, thread));
            let thread = dynamic.thread;
            scrollable(
                column! {
                    card(bili, &dynamic, false);
                    comments;
                }
                .gap(Space::LOOSE)
                .padding(Inset::all(grid::PADDING))
                .fill_width(),
            )
            .place(&bili.here().page_place)
            .shows(id.to_owned())
            .on_approach_end(move |bili: &mut Bili| {
                if let Some(thread) = thread {
                    bili.load_comments(thread, true);
                } else {
                    skip_view();
                }
            })
            .fill()
            .any()
        }
        Some(Loadable::Failed(error)) => {
            let retried = id.to_owned();
            super::failed(error, move |bili: &mut Bili| {
                bili.here_mut().feeds.dynamics.forget(&retried);
                bili.load_dynamic(retried.clone());
            })
        }
        _ => super::loading(),
    };
    super::framed(bili, tr!("bilibili.dynamics.title"), None, None, body)
}

pub(crate) fn card(bili: &Bili, dynamic: &Dynamic, openable: bool) -> Element {
    let author = dynamic.author.clone();
    let mid = author.mid;
    let when = [
        dynamic.published.map(wording::since),
        Some(dynamic.action.clone()).filter(|action| !action.is_empty()),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let liked = bili.is_dynamic_liked(dynamic);
    let likes = dynamic.stat.likes + u64::from(liked && !dynamic.liked)
        - u64::from(!liked && dynamic.liked);
    let (liking, opened, forwarded_id) = (dynamic.clone(), dynamic.id.clone(), dynamic.id.clone());
    let body = column! {
        row! {
            container(pictures::face(&author.face, &author.name, FACE)).on_press(move |bili: &mut Bili| bili.open_user(mid));
            column! {
                text(author.name.clone()).label().semibold().no_wrap();
                text(when).caption().muted().no_wrap();
            }
            .grow(1.0)
            .min_width(0.0);
            if dynamic.pinned {
                text(tr!("bilibili.dynamics.pinned")).caption().color(brand::accent());
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        content(dynamic);
        dynamic.forwarded.as_ref().map(|original| {
            container(content_with_author(original))
                .padding(Inset::all(Space::NORMAL))
                .background(palette().surface_variant)
                .radius(Corner::Panel)
                .fill_width()
        });
        row! {
            button(row! {
                icon(MaterialSymbol::SHARE).extent(Length::px(18.0));
                text(wording::count(dynamic.stat.forwards)).caption().tabular();
            }
            .gap(Space::HAIR)
            .align_items(Align::Center))
            .ghost()
            .small()
            .on_press(move |bili: &mut Bili| bili.post_dynamic(Some(forwarded_id.clone())))
            .tooltip(tr!("bilibili.dynamics.forward"));
            button(row! {
                icon(MaterialSymbol::CHAT_BUBBLE).extent(Length::px(18.0));
                text(wording::count(dynamic.stat.comments)).caption().tabular();
            }
            .gap(Space::HAIR)
            .align_items(Align::Center))
            .ghost()
            .small()
            .on_press(move |bili: &mut Bili| bili.go(Route::Dynamic(opened.clone())))
            .tooltip(tr!("bilibili.dynamics.comments"));
            button(row! {
                motion::swap(liked, icon(MaterialSymbol::THUMB_UP).extent(Length::px(18.0)).color(if liked { brand::accent() } else { palette().text }));
                text(wording::count(likes)).caption().tabular();
            }
            .gap(Space::HAIR)
            .align_items(Align::Center))
            .ghost()
            .small()
            .on_press(move |bili: &mut Bili| bili.like_dynamic(&liking))
            .tooltip(tr!("bilibili.dynamics.like"));
        }
        .gap(Space::LOOSE)
        .align_items(Align::Center);
    }
    .gap(Space::SNUG)
    .fill_width();
    let body = super::panel(body, Space::NORMAL).fill_width();
    let id = dynamic.id.clone();
    match openable && !id.is_empty() {
        true => container(body)
            .on_press(move |bili: &mut Bili| bili.go(Route::Dynamic(id.clone())))
            .fill_width()
            .any(),
        false => body.any(),
    }
}

fn content_with_author(dynamic: &Dynamic) -> Element {
    let mid = dynamic.author.mid;
    column! {
        container(text(format!("@{}", dynamic.author.name)).label().semibold().color(brand::link()))
            .on_press(move |bili: &mut Bili| bili.open_user(mid));
        content(dynamic);
    }
    .gap(Space::TIGHT)
    .fill_width()
    .any()
}

fn content(dynamic: &Dynamic) -> Element {
    let text_part = (!dynamic.text.is_empty()).then(|| {
        social_surface::rich(
            &dynamic.text,
            15.0,
            1.5,
            brand::link(),
            rikka_ui::hash_of(&dynamic.id),
            |bili: &mut Bili, url: String| bili.follow_url(url),
        )
    });
    column! {
        dynamic.title.clone().map(|title| text(title).label().bold());
        text_part;
        body(&dynamic.body);
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn body(body: &DynamicBody) -> Element {
    match body {
        DynamicBody::None => Element::empty(),
        DynamicBody::Video(video) => video_row(video, VIDEO_THUMB, None),
        DynamicBody::Pictures(pictures) => picture_grid(pictures),
        DynamicBody::Article {
            title,
            summary,
            cover,
            url,
        } => {
            let url = url.clone();
            container(
                row! {
                    cover.as_ref().map(|cover| pictures::framed(cover, 120.0, 80.0, 6.0));
                    column! {
                        text(title.clone()).label().semibold();
                        text(summary.clone()).caption().muted();
                    }
                    .gap(Space::HAIR)
                    .grow(1.0)
                    .min_width(0.0);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            )
            .padding(Inset::all(Space::SNUG))
            .background(palette().surface_variant)
            .radius(Corner::Control)
            .on_press(move |bili: &mut Bili| bili.follow_url(url.clone()))
            .fill_width()
            .any()
        }
        DynamicBody::Live {
            room,
            title,
            cover,
            live,
            audience,
        } => {
            let room = *room;
            container(
                row! {
                    pictures::framed(cover, 160.0, 90.0, 6.0);
                    column! {
                        text(title.clone()).label().semibold();
                        text(match live {
                            true => format!("{} · {audience}", tr!("bilibili.live.badge")),
                            false => tr!("bilibili.live.offline").to_string(),
                        })
                        .caption()
                        .color(if *live { brand::accent() } else { palette().text_muted });
                    }
                    .gap(Space::HAIR)
                    .grow(1.0)
                    .min_width(0.0);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center),
            )
            .on_press(move |bili: &mut Bili| bili.go(Route::Room(room)))
            .fill_width()
            .any()
        }
        DynamicBody::Unavailable(reason) => text(match reason.is_empty() {
            true => tr!("bilibili.dynamics.unsupported").to_string(),
            false => reason.clone(),
        })
        .caption()
        .muted()
        .any(),
    }
}

fn picture_grid(pictures_list: &[Image]) -> Element {
    let shown: Vec<&Image> = pictures_list.iter().take(MOST_PICTURES).collect();
    let columns = match shown.len() {
        1 => 1,
        2 | 4 => 2,
        _ => 3,
    };
    let side = (PICTURE_ROW - (columns as f32 - 1.0) * 4.0) / columns as f32;
    let cells: Vec<Element> = shown
        .iter()
        .map(|image| {
            let url = image.url.clone();
            let cell = match columns {
                1 => pictures::natural(
                    &image.url,
                    PICTURE_ROW.min(image.width.max(1) as f32),
                    (image.width, image.height),
                ),
                _ => pictures::framed(&image.url, side, side, 6.0),
            };
            container(cell)
                .on_press(move |bili: &mut Bili| bili.follow_url(url.clone()))
                .any()
        })
        .collect();
    row_of(cells)
        .gap(Space::HAIR)
        .wrap_items()
        .width(PICTURE_ROW)
        .any()
}
