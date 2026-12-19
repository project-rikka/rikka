use std::sync::Arc;

use bilibili_api::{Address, Bvid, Collection, Relation, Thread, Video, VideoDetail};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::Loadable;

use crate::cards::{follow_button, video_row};
use crate::controls::{Stage, surface};
use crate::downloads::Wanted;
use crate::hub::Bili;
use crate::nav::Route;
use crate::{brand, pictures, wording};

const SIDE: f32 = 380.0;
const SIDE_THUMB: f32 = 160.0;
const GAP: f32 = 24.0;
const MOST_PLAYER: f32 = 1280.0;
const FACE: f32 = 44.0;
const DESCRIPTION_LINES: f32 = 4.0;
const DESCRIPTION_LINE: f32 = 22.0;

pub(crate) fn view(bili: &Bili, bvid: &Bvid, part: u32) -> Element {
    let feeds = bili.here().feeds.seen();
    let detail = feeds.videos.get(bvid).cloned();
    let width = super::content_width(bili);
    let wide = bili.here().is_wide();
    let main_width = match wide {
        true => (width - SIDE - GAP).min(MOST_PLAYER),
        false => width.min(MOST_PLAYER),
    };
    let ready = detail.as_ref().and_then(Loadable::ready).cloned();
    let mut main: Vec<Element> = vec![
        container(component(
            |bili: &Bili| bili,
            |bili: &Bili| surface(bili, Stage::Page),
        ))
        .size(Length::px(main_width), Length::px(main_width * 9.0 / 16.0))
        .radius(Corner::Panel)
        .clip_content()
        .any(),
        danmaku_composer(bili),
    ];
    match &detail {
        Some(Loadable::Failed(error)) => {
            let retried = bvid.clone();
            main.push(super::failed(error.clone(), move |bili: &mut Bili| {
                bili.here_mut().feeds.videos.forget(&retried);
                bili.load_video(retried.clone());
            }));
        }
        Some(Loadable::Loading) | None => main.push(super::loading()),
        Some(Loadable::Ready(detail)) => {
            main.extend(info(bili, detail, part));
        }
    }
    let side = ready.as_ref().map(side).unwrap_or_else(Element::empty);
    let comments = super::comments::section(bili, Thread::video(bvid.to_aid()));
    let page = match wide {
        true => row! {
            column! {
                column_of(main).gap(Space::NORMAL).fill_width();
                comments;
            }
            .gap(Space::LOOSE)
            .width(main_width);
            container(side).width(SIDE);
        }
        .gap(GAP)
        .align_items(Align::Start)
        .padding(Inset::all(super::grid::PADDING))
        .any(),
        false => column! {
            column_of(main).gap(Space::NORMAL).fill_width();
            side;
            comments;
        }
        .gap(Space::LOOSE)
        .padding(Inset::all(super::grid::PADDING))
        .width(main_width + super::grid::PADDING * 2.0)
        .any(),
    };
    let thread = Thread::video(bvid.to_aid());
    let title = ready
        .as_ref()
        .map(|detail| detail.video.title.clone())
        .unwrap_or_default();
    column! {
        super::bar(bili, title, None);
        rule();
        scrollable(container(page).align_x(Align::Center).fill_width())
            .place(&bili.here().page_place)
            .shows(bvid.clone())
            .on_approach_end(move |bili: &mut Bili| bili.load_comments(thread, true))
            .grow(1.0)
            .fill_width();
    }
    .fill()
    .any()
}

fn danmaku_composer(bili: &Bili) -> Element {
    bili.chosen.read();
    let shown = bili.preferences.choices.danmaku.shown;
    row! {
        button(icon(if shown { MaterialSymbol::SUBTITLES } else { MaterialSymbol::SUBTITLES_OFF }).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Bili::toggle_danmaku)
            .tooltip(tr!("bilibili.player.danmaku"));
        text_field(&bili.here().danmaku_draft)
            .placeholder(match bili.is_signed_in() {
                true => tr!("bilibili.danmaku.placeholder"),
                false => tr!("bilibili.danmaku.sign-in"),
            })
            .max_len(crate::playback::MOST_DANMAKU)
            .enabled(bili.is_signed_in())
            .on_submit(Bili::send_danmaku)
            .grow(1.0);
        button(text(tr!("bilibili.danmaku.send")))
            .primary()
            .enabled(bili.is_signed_in())
            .on_press(Bili::send_danmaku);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn stat(symbol: MaterialSymbol, value: u64) -> Element {
    row! {
        icon(symbol).extent(Length::px(16.0)).color(palette().text_muted);
        text(wording::count(value)).caption().muted().no_wrap();
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
    .any()
}

fn action(symbol: MaterialSymbol, label: String, lit: bool, tint: Color) -> Element {
    let glyph = icon(symbol).extent(Length::px(22.0));
    let glyph = match lit {
        true => glyph.filled().color(tint),
        false => glyph.color(palette().text),
    };
    column! {
        motion::swap(lit, glyph);
        text(label).caption().no_wrap().tabular();
    }
    .gap(Space::HAIR)
    .align_items(Align::Center)
    .any()
}

fn info(bili: &Bili, detail: &Arc<VideoDetail>, part: u32) -> Vec<Element> {
    let video = &detail.video;
    let relation: Relation = bili
        .here()
        .feeds
        .seen()
        .relations
        .get(&video.bvid)
        .copied()
        .unwrap_or_default();
    let mut parts = Vec::new();
    parts.push(
        text(video.title.clone())
            .heading()
            .bold()
            .fill_width()
            .any(),
    );
    parts.push(
        row! {
            stat(MaterialSymbol::PLAY_CIRCLE, video.stat.views);
            stat(MaterialSymbol::SUBTITLES, video.stat.danmaku);
            if let Some(published) = video.published {
                text(wording::since(published)).caption().muted().no_wrap();
            }
            text(video.bvid.to_string()).caption().muted().no_wrap();
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .any(),
    );
    let owner = video.owner.clone();
    let mid = owner.mid;
    parts.push(
        row! {
            container(pictures::face(&owner.face, &owner.name, FACE)).on_press(move |bili: &mut Bili| bili.open_user(mid));
            column! {
                text(owner.name.clone()).label().semibold().no_wrap();
                text(tr!("bilibili.user.fans", count = wording::count(detail.fans).as_str())).caption().muted();
            }
            .grow(1.0)
            .min_width(0.0);
            follow_button(bili, mid, detail.following);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width()
        .any(),
    );
    parts.push(actions(detail, relation, part));
    parts.push(description(bili, detail));
    if !detail.tags.is_empty() {
        let tags: Vec<Element> = detail
            .tags
            .iter()
            .map(|tag| {
                let query = tag.clone();
                button(text(tag.clone()).caption().no_wrap())
                    .secondary()
                    .small()
                    .on_press(move |bili: &mut Bili| bili.search_for(query.clone()))
                    .any()
            })
            .collect();
        parts.push(
            row_of(tags)
                .gap(Space::TIGHT)
                .wrap_items()
                .fill_width()
                .any(),
        );
    }
    if detail.parts.len() > 1 {
        parts.push(part_list(detail, part));
    }
    parts
}

fn actions(detail: &Arc<VideoDetail>, relation: Relation, part: u32) -> Element {
    let video = &detail.video;
    let (like, coin, file, triple, later) = (
        video.bvid.clone(),
        video.bvid.clone(),
        video.aid,
        video.bvid.clone(),
        video.aid,
    );
    let link = Address::Video {
        bvid: video.bvid.clone(),
        part: Some(part),
        at: None,
    }
    .url();
    let cid = detail
        .parts
        .iter()
        .find(|known| known.page == part)
        .map(|known| known.cid)
        .or(video.cid);
    let downloadable = cid.map(|cid| Wanted {
        bvid: video.bvid.clone(),
        cid,
        part: (detail.parts.len() > 1).then_some(part),
        title: video.title.clone(),
        cover: video.cover.clone(),
    });
    let download = downloadable.map(|wanted| {
        button(icon(MaterialSymbol::DOWNLOAD).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(move |bili: &mut Bili| bili.download(wanted.clone()))
            .tooltip(tr!("bilibili.video.download"))
    });
    row! {
        button(action(MaterialSymbol::THUMB_UP, wording::count(video.stat.likes + u64::from(relation.liked)), relation.liked, brand::accent()))
            .ghost()
            .on_press(move |bili: &mut Bili| bili.like_video(like.clone()))
            .tooltip(tr!("bilibili.video.like"));
        button(action(MaterialSymbol::PAID, wording::count(video.stat.coins + u64::from(relation.coins)), relation.coins > 0, brand::coin()))
            .ghost()
            .on_press(move |bili: &mut Bili| bili.open_coining(coin.clone()))
            .tooltip(tr!("bilibili.video.coin"));
        button(action(MaterialSymbol::STAR, wording::count(video.stat.favorites), relation.favorited, brand::coin()))
            .ghost()
            .on_press(move |bili: &mut Bili| bili.open_filing(file))
            .tooltip(tr!("bilibili.video.favorite"));
        button(action(MaterialSymbol::AUTO_AWESOME, tr!("bilibili.video.triple").to_string(), relation.liked && relation.coins > 0 && relation.favorited, brand::accent()))
            .ghost()
            .on_press(move |bili: &mut Bili| bili.triple(triple.clone()))
            .tooltip(tr!("bilibili.video.triple-hint"));
        spacer().grow(1.0);
        button(icon(MaterialSymbol::WATCH_LATER).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(move |bili: &mut Bili| bili.watch_later(later, true))
            .tooltip(tr!("bilibili.video.later"));
        button(icon(MaterialSymbol::LINK).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(move |bili: &mut Bili| bili.copy_link(link.clone()))
            .tooltip(tr!("bilibili.video.copy-link"));
        download;
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .fill_width()
    .any()
}

fn description(bili: &Bili, detail: &Arc<VideoDetail>) -> Element {
    let open = *bili.here().description_open;
    let rendered = crate::translation::rich(
        &bili.translations,
        &crate::translation::description_item(detail.video.aid.get()),
        &detail.description,
        &[],
    );
    let phase = rendered.phase;
    let body = motion::swap(phase, rendered.body);
    let note = rendered.note.map(|note| motion::swap(phase, note));
    let body = match open {
        true => body,
        false => container(body)
            .max_height(Length::px(DESCRIPTION_LINES * DESCRIPTION_LINE))
            .clip_content()
            .fill_width()
            .any(),
    };
    let content = column! {
        body;
        note;
        button(text(match open {
            true => tr!("bilibili.video.less"),
            false => tr!("bilibili.video.more"),
        }))
        .ghost()
        .small()
        .on_press(|bili: &mut Bili| {
            let open = !*bili.here().description_open;
            bili.here_mut().description_open.set(open);
        });
    }
    .gap(Space::TIGHT)
    .fill_width();
    super::panel(content, Space::NORMAL).fill_width().any()
}

fn part_list(detail: &Arc<VideoDetail>, current: u32) -> Element {
    let bvid = detail.video.bvid.clone();
    let chips: Vec<Element> = detail
        .parts
        .iter()
        .map(|known| {
            let page = known.page;
            let bvid = bvid.clone();
            let face = button(text(format!("P{page} {}", known.title)).caption().no_wrap()).small();
            let face = match page == current {
                true => face.primary(),
                false => face.secondary(),
            };
            face.on_press(move |bili: &mut Bili| {
                bili.retab(Route::Video {
                    bvid: bvid.clone(),
                    part: Some(page),
                })
            })
            .any()
        })
        .collect();
    column! {
        text(tr!("bilibili.video.parts", count = detail.parts.len() as i64)).label().semibold();
        row_of(chips).gap(Space::TIGHT).wrap_items().fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn collection(collection: &Collection, current: &Bvid) -> Element {
    let rows: Vec<Element> = collection
        .videos
        .iter()
        .enumerate()
        .map(|(index, video)| {
            let chosen = &video.bvid == current;
            let watched = video.clone();
            container(
                row! {
                    text((index + 1).to_string()).caption().muted().tabular().width(28.0);
                    text(video.title.clone())
                        .label()
                        .weight(if chosen { font::BOLD } else { font::REGULAR })
                        .color(if chosen { brand::accent() } else { palette().text })
                        .no_wrap()
                        .grow(1.0)
                        .min_width(0.0);
                    text(wording::length(video.duration)).caption().muted().tabular();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .padding(Inset::xy(Space::SNUG, Space::TIGHT))
                .fill_width(),
            )
            .radius(Corner::Control)
            .on_press(move |bili: &mut Bili| bili.watch(&watched))
            .fill_width()
            .any()
        })
        .collect();
    column! {
        text(tr!("bilibili.video.collection", title = collection.title.as_str())).label().semibold();
        container(scrollable(column_of(rows).fill_width()).max_height(Length::px(360.0)).fill_width())
            .radius(Corner::Panel)
            .border(1.0, palette().outline)
            .clip_content()
            .fill_width();
    }
    .gap(Space::SNUG)
    .fill_width()
    .any()
}

fn side(detail: &Arc<VideoDetail>) -> Element {
    let related: Vec<Element> = detail
        .related
        .iter()
        .map(|video: &Video| video_row(video, SIDE_THUMB, None))
        .collect();
    column! {
        detail.collection.as_ref().map(|known| collection(known, &detail.video.bvid));
        text(tr!("bilibili.video.related")).label().semibold();
        column_of(related).gap(Space::NORMAL).fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}
