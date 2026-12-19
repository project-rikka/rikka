use bilibili_api::RoomId;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::Loadable;

use super::grid::{self, Mode};
use super::tabs_strip;
use crate::cards::follow_button;
use crate::controls::{Stage, surface};
use crate::hub::Bili;
use crate::nav::{LiveTab, Route};
use crate::streams::ChatLine;
use crate::{brand, pictures};

const CHAT: f32 = 340.0;
const FACE: f32 = 40.0;
const MOST_LIVE_TEXT: usize = 40;

pub(crate) fn list(bili: &Bili, tab: LiveTab) -> Element {
    let route = Route::Live(tab);
    let Some(source) = route.source() else {
        return spacer().any();
    };
    let signed_in = bili.is_signed_in();
    let tabs = tabs_strip(
        vec![
            tr!("bilibili.live.recommended"),
            tr!("bilibili.live.following"),
        ],
        match tab {
            LiveTab::Recommended => 0,
            LiveTab::Following => 1,
        },
        move |bili: &mut Bili, index: usize| match (index, signed_in) {
            (0, _) => bili.retab(Route::Live(LiveTab::Recommended)),
            (_, true) => bili.retab(Route::Live(LiveTab::Following)),
            (_, false) => bili.ask_sign_in(),
        },
    );
    let body = grid::feed(bili, &source, Mode::Tiles, None, tr!("bilibili.live.empty"));
    super::framed(bili, tr!("bilibili.nav.live"), None, Some(tabs), body)
}

pub(crate) fn room(bili: &Bili, room: RoomId) -> Element {
    let info = bili.here().feeds.seen().rooms.get(&room).cloned();
    let wide = bili.here().is_wide();
    let width = super::content_width(bili);
    let player_width = match wide {
        true => width - CHAT - Space::LOOSE.px(),
        false => width,
    };
    let header = match &info {
        Some(Loadable::Ready(info)) => {
            let anchor = info.anchor.clone();
            let mid = anchor.mid;
            row! {
                container(pictures::face(&anchor.face, &anchor.name, FACE)).on_press(move |bili: &mut Bili| bili.open_user(mid));
                column! {
                    text(info.title.clone()).label().semibold().no_wrap();
                    text([anchor.name.clone(), info.area.clone()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · "))
                        .caption()
                        .muted()
                        .no_wrap();
                }
                .grow(1.0)
                .min_width(0.0);
                follow_button(bili, mid, false);
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width()
            .any()
        }
        Some(Loadable::Failed(error)) => text(error.clone()).caption().danger().any(),
        _ => super::loading(),
    };
    let stage = column! {
        container(component(|bili: &Bili| bili, |bili: &Bili| surface(bili, Stage::Page)))
            .size(Length::px(player_width), Length::px(player_width * 9.0 / 16.0))
            .radius(Corner::Panel)
            .clip_content();
        header;
    }
    .gap(Space::NORMAL)
    .width(player_width);
    let chat = component(|bili: &Bili| bili, chat);
    let page = match wide {
        true => row! {
            stage;
            chat.width(CHAT).fill_height();
        }
        .gap(Space::LOOSE)
        .align_items(Align::Start)
        .padding(Inset::all(grid::PADDING))
        .fill()
        .any(),
        false => scrollable(
            column! {
                stage;
                chat.height(420.0).fill_width();
            }
            .gap(Space::LOOSE)
            .padding(Inset::all(grid::PADDING))
            .fill_width(),
        )
        .fill()
        .any(),
    };
    let title = info.as_ref().and_then(Loadable::ready).map_or_else(
        || tr!("bilibili.nav.live").to_string(),
        |info| info.anchor.name.clone(),
    );
    super::framed(bili, title, None, None, page)
}

fn chat(bili: &Bili) -> Element {
    bili.playing.read();
    let Some(player) = bili.player.as_ref().filter(|player| player.is_live()) else {
        return Element::empty();
    };
    let lines = player.log.lines();
    let super_chats: Vec<Element> = player
        .log
        .super_chats()
        .iter()
        .map(|chat| {
            container(
                column! {
                    row! {
                        text(chat.name.clone()).caption().semibold().color(Color::WHITE).no_wrap().grow(1.0);
                        text(format!("¥{}", chat.price)).caption().bold().color(Color::WHITE);
                    }
                    .align_items(Align::Center);
                    text(chat.text.clone()).label().color(Color::WHITE);
                }
                .gap(Space::HAIR),
            )
            .padding(Inset::all(Space::SNUG))
            .background(Color::parse_hex(&chat.color).unwrap_or(brand::accent()))
            .radius(Corner::Control)
            .fill_width()
            .any()
        })
        .collect();
    let count = lines.len();
    let list = lazy_column(count, move |slot| line(&lines[slot.index]))
        .estimate(22.0)
        .gap(Space::HAIR)
        .padding(Inset::all(Space::SNUG))
        .follow(true)
        .place(&bili.here().side_place)
        .shows("bilibili-live-chat")
        .fill();
    let signed_in = bili.is_signed_in();
    let content = column! {
        column_of(super_chats).gap(Space::TIGHT).fill_width();
        list.grow(1.0).fill_width();
        row! {
            text_field(&bili.here().danmaku_draft)
                .placeholder(match signed_in {
                    true => tr!("bilibili.danmaku.placeholder"),
                    false => tr!("bilibili.danmaku.sign-in"),
                })
                .max_len(MOST_LIVE_TEXT)
                .enabled(signed_in)
                .on_submit(Bili::send_danmaku)
                .grow(1.0);
            button(text(tr!("bilibili.danmaku.send"))).primary().enabled(signed_in).on_press(Bili::send_danmaku);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::SNUG)
    .fill();
    super::panel(content, Space::SNUG).fill().any()
}

fn line(line: &ChatLine) -> Element {
    match line {
        ChatLine::Said { name, text: said, medal, own } => row! {
            medal.as_ref().map(|(badge, level)| {
                container(text(format!("{badge} {level}")).caption().color(Color::WHITE).no_wrap())
                    .padding(Inset::xy(Space::HAIR, Space::NONE))
                    .radius(Corner::Detail)
                    .background(brand::link())
            });
            text(format!("{name}:")).caption().semibold().color(if *own { brand::accent() } else { palette().text_muted }).no_wrap();
            text(said.clone()).caption().grow(1.0).min_width(0.0);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Start)
        .fill_width()
        .any(),
        ChatLine::Gift { name, gift, count } => text(tr!("bilibili.live.gift", name = name.as_str(), gift = gift.as_str(), count = *count as i64))
            .caption()
            .color(brand::coin())
            .any(),
        ChatLine::Notice(notice) => text(notice.clone()).caption().muted().any(),
    }
}
