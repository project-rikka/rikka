use bilibili_api::FolderId;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::controls::{Stage as PlayerStage, surface};
use crate::hub::{Bili, Coining, Filing, Stage};
use crate::nav::Route;
use crate::{brand, keys, pages, rail, signing};

const BODY: &str = "bilibili-desk";
const SEARCH_FIELD: &str = "bilibili-search";
const SIGN_IN: usize = 0;
const CONNECTING: usize = 1;
const DESK: usize = 2;
const SHEET: f32 = 420.0;
const SEARCH: f32 = 520.0;
const MINI_WIDTH: f32 = 128.0;
const MINI_TITLE: f32 = 220.0;

pub(crate) fn body() -> (&'static str, social_kit::ViewId) {
    (BODY, Bili::here_id())
}

pub(crate) fn framed() -> Element {
    keys::bind(container(component(|bili: &Bili| bili, view)).fill()).any()
}

fn view(bili: &Bili) -> Element {
    let watching = matches!(bili.here().nav.top(), Route::Video { .. } | Route::Room(_));
    if bili.is_fullscreen() && watching {
        return surface(bili, PlayerStage::Page).fill().any();
    }
    let (rank, name, page) = match bili.stage() {
        Stage::SignIn => (
            SIGN_IN,
            "sign-in",
            component(|bili: &Bili| bili, signing::view).any(),
        ),
        Stage::Connecting => (
            CONNECTING,
            "connecting",
            component(|bili: &Bili| bili, connecting).any(),
        ),
        Stage::Desk => (DESK, "desk", component(|bili: &Bili| bili, desk).any()),
    };
    page_stack(rank, page.fill())
        .named(name)
        .fill()
        .background(palette().background)
        .any()
}

fn desk(_: &Bili) -> Element {
    let columns = row! {
        component(|bili: &Bili| bili, rail::view).fill_height();
        rule_upright();
        component(|bili: &Bili| bili, center).grow(1.0).fill_height();
    }
    .fill();
    column_of(vec![
        columns.build().keyed(body()),
        component(|bili: &Bili| bili, overlays).any(),
    ])
    .fill()
    .any()
}

fn center(bili: &Bili) -> Element {
    let toast = bili.here().toast.as_ref().map(|toast| {
        banner(toast.message.clone())
            .symbol(MaterialSymbol::INFO)
            .tint(brand::accent())
            .on_dismiss(tr!("bilibili.dismiss"), Bili::dismiss_toast)
            .fill_width()
    });
    column! {
        search_bar(bili);
        collapsible(toast).fill_width();
        component(|bili: &Bili| bili, pages::view).grow(1.0).fill_width();
    }
    .fill()
    .any()
}

fn search_bar(bili: &Bili) -> Element {
    let field = search_field(&bili.here().search)
        .placeholder(tr!("bilibili.search.placeholder"))
        .on_change(|bili: &mut Bili| bili.suggest())
        .on_submit(Bili::submit_search)
        .width(SEARCH)
        .build()
        .keyed((SEARCH_FIELD, Bili::here_id()));
    row! {
        spacer().grow(1.0);
        field;
        spacer().grow(1.0);
    }
    .align_items(Align::Center)
    .padding(Inset::xy(Space::LOOSE, Space::SNUG))
    .fill_width()
    .any()
}

fn overlays(bili: &Bili) -> Element {
    let mut layers: Vec<Element> = Vec::new();
    if let Some(suggestions) = bili.here().suggestions.as_ref() {
        layers.push(suggestion_list(suggestions));
    }
    if let Some(coining) = bili.here().coining.as_ref() {
        layers.extend(coin_sheet(coining));
    }
    if let Some(filing) = bili.here().filing.as_ref() {
        layers.extend(folder_sheet(bili, filing));
    }
    column_of(layers).any()
}

fn suggestion_list(suggestions: &[String]) -> Element {
    let rows: Vec<Element> = suggestions
        .iter()
        .map(|suggestion| {
            let query = suggestion.clone();
            container(
                row! {
                    icon(MaterialSymbol::SEARCH).extent(Length::px(18.0)).color(palette().text_muted);
                    text(suggestion.clone()).label().no_wrap();
                }
                .gap(Space::SNUG)
                .align_items(Align::Center),
            )
            .padding(Inset::xy(Space::NORMAL, Space::SNUG))
            .on_press(move |bili: &mut Bili| bili.search_for(query.clone()))
            .fill_width()
            .any()
        })
        .collect();
    container(column_of(rows).fill_width())
        .background(palette().surface)
        .radius(Corner::Panel)
        .padding(Inset::xy(Space::NONE, Space::TIGHT))
        .transition(emerge())
        .keyed("bilibili-suggestions")
        .anchored(Anchor::below((SEARCH_FIELD, Bili::here_id())).match_target_width())
        .any()
}

fn coin_sheet(coining: &Coining) -> Vec<Element> {
    let count = coining.count;
    let like = coining.like;
    let content = column! {
        text(tr!("bilibili.video.coin-title")).title().bold();
        segmented((count as usize).saturating_sub(1))
            .segments([tr!("bilibili.video.coin-one"), tr!("bilibili.video.coin-two")])
            .on_select(move |bili: &mut Bili, index: usize| bili.set_coining(index as u32 + 1, like))
            .fill_width();
        row! {
            switch(like).on_toggle(move |bili: &mut Bili, on: bool| bili.set_coining(count, on));
            text(tr!("bilibili.video.coin-like")).label();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center);
        row! {
            spacer().grow(1.0);
            button(text(tr!("bilibili.cancel"))).ghost().on_press(Bili::close_coining);
            button(text(tr!("bilibili.video.coin-give"))).primary().on_press(Bili::give_coins);
        }
        .gap(Space::SNUG)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::LOOSE))
    .fill_width();
    sheet(content)
        .width(SHEET)
        .centered_on(body())
        .keyed("bilibili-coins")
        .on_dismiss(Bili::close_coining)
        .with_scrim()
}

fn folder_sheet(bili: &Bili, filing: &Filing) -> Vec<Element> {
    let folders = bili
        .here()
        .feeds
        .seen()
        .folders
        .as_ref()
        .and_then(|folders| folders.ready())
        .cloned()
        .unwrap_or_default();
    let rows: Vec<Element> = folders
        .iter()
        .map(|folder| {
            let id: FolderId = folder.id;
            let chosen = filing.chosen.contains(&id);
            row! {
                checkbox(chosen).on_toggle(move |bili: &mut Bili, _: bool| bili.toggle_folder(id));
                text(folder.title.clone()).label().grow(1.0).min_width(0.0);
                text(tr!("bilibili.favorites.count", count = i64::from(folder.count))).caption().muted();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width()
            .any()
        })
        .collect();
    let content = column! {
        text(tr!("bilibili.video.favorite-title")).title().bold();
        column_of(rows).gap(Space::TIGHT).fill_width();
        row! {
            spacer().grow(1.0);
            button(text(tr!("bilibili.cancel"))).ghost().on_press(Bili::close_filing);
            button(text(tr!("bilibili.save"))).primary().on_press(Bili::save_filing);
        }
        .gap(Space::SNUG)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .padding(Inset::all(Space::LOOSE))
    .fill_width();
    sheet(content)
        .width(SHEET)
        .centered_on(body())
        .keyed("bilibili-folders")
        .on_dismiss(Bili::close_filing)
        .with_scrim()
}

fn connecting(bili: &Bili) -> Element {
    let name = bili
        .saved
        .iter()
        .find(|saved| Some(saved.key.as_str()) == bili.current_key())
        .map(|saved| saved.account.name.clone())
        .unwrap_or_default();
    let failure = bili.failure().map(str::to_owned);
    container(
        column! {
            icon(brand::mark()).extent(Length::px(40.0)).color(brand::accent());
            match &failure {
                Some(_) => icon(MaterialSymbol::CLOUD_OFF).extent(Length::px(32.0)).color(palette().danger).any(),
                None => spinner().any(),
            };
            text(tr!("bilibili.connecting", name = name.as_str())).heading().semibold();
            if let Some(failure) = failure.clone() {
                text(failure).caption().danger().align(TextAlign::Center).fill_width();
            }
            row! {
                if failure.is_some() {
                    button(text(tr!("bilibili.retry"))).primary().on_press(Bili::retry);
                    button(text(tr!("bilibili.accounts.sign-in-again"))).secondary().on_press(Bili::sign_in);
                }
                button(text(tr!("bilibili.accounts.browse-as-guest"))).ghost().on_press(|bili: &mut Bili| bili.switch_account(None));
            }
            .gap(Space::SNUG);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .width(420.0),
    )
    .center()
    .fill()
    .any()
}

pub(crate) fn mini_player(bili: &Bili) -> Option<Element> {
    bili.playing.read();
    let player = bili.player.as_ref()?;
    if bili.showing_view().is_some() {
        return None;
    }
    let playing = player.is_playing();
    let title = player.subject.title().to_owned();
    let owner = player.subject.owner().name.clone();
    Some(
        row! {
            container(surface(bili, PlayerStage::Mini))
                .size(Length::px(MINI_WIDTH), Length::px(MINI_WIDTH * 9.0 / 16.0))
                .radius(Corner::Detail)
                .clip_content();
            container(
                column! {
                    text(title).label().semibold().no_wrap();
                    text(owner).caption().muted().no_wrap();
                }
                .gap(Space::HAIR),
            )
            .width(MINI_TITLE)
            .on_press(Bili::reopen_playing);
            button(icon(if playing { MaterialSymbol::PAUSE } else { MaterialSymbol::PLAY_ARROW }).extent(Length::px(22.0)))
                .ghost()
                .icon_only()
                .on_press(Bili::play_pause)
                .tooltip(if playing { tr!("bilibili.player.pause") } else { tr!("bilibili.player.play") });
            button(icon(MaterialSymbol::CLOSE).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Bili::stop_player)
                .tooltip(tr!("bilibili.player.close"));
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .any(),
    )
}
