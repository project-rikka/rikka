use bilibili_api::Zone;
use rikka_app::prelude::*;
use rikka_widgets::column;

use super::grid::{self, Mode};
use super::{framed, tabs_strip};
use crate::hub::Bili;
use crate::nav::{HomeTab, Route};

pub(crate) fn zone_label(zone: Zone) -> Label {
    match zone {
        Zone::All => tr!("bilibili.zone.all"),
        Zone::Animation => tr!("bilibili.zone.animation"),
        Zone::Music => tr!("bilibili.zone.music"),
        Zone::Dance => tr!("bilibili.zone.dance"),
        Zone::Gaming => tr!("bilibili.zone.gaming"),
        Zone::Knowledge => tr!("bilibili.zone.knowledge"),
        Zone::Technology => tr!("bilibili.zone.technology"),
        Zone::Sports => tr!("bilibili.zone.sports"),
        Zone::Cars => tr!("bilibili.zone.cars"),
        Zone::Life => tr!("bilibili.zone.life"),
        Zone::Food => tr!("bilibili.zone.food"),
        Zone::Animals => tr!("bilibili.zone.animals"),
        Zone::Kichiku => tr!("bilibili.zone.kichiku"),
        Zone::Fashion => tr!("bilibili.zone.fashion"),
        Zone::Entertainment => tr!("bilibili.zone.entertainment"),
        Zone::Film => tr!("bilibili.zone.film"),
    }
}

pub(crate) fn view(bili: &Bili, tab: HomeTab) -> Element {
    let route = Route::Home(tab);
    let Some(source) = route.source() else {
        return spacer().any();
    };
    let picked = match tab {
        HomeTab::Recommended => 0,
        HomeTab::Popular => 1,
        HomeTab::Ranking(_) => 2,
    };
    let tabs = tabs_strip(
        vec![
            tr!("bilibili.home.recommended"),
            tr!("bilibili.home.popular"),
            tr!("bilibili.home.ranking"),
        ],
        picked,
        |bili: &mut Bili, index: usize| {
            let tab = match index {
                0 => HomeTab::Recommended,
                1 => HomeTab::Popular,
                _ => HomeTab::Ranking(Zone::All),
            };
            bili.retab(Route::Home(tab));
        },
    );
    let strip = match tab {
        HomeTab::Ranking(zone) => column! {
            tabs;
            zones(zone);
        }
        .gap(Space::SNUG)
        .fill_width()
        .any(),
        _ => tabs,
    };
    let mode = match tab {
        HomeTab::Ranking(_) => Mode::Ranked,
        _ => Mode::Tiles,
    };
    let body = grid::feed(bili, &source, mode, None, tr!("bilibili.feed.empty"));
    framed(bili, tr!("bilibili.nav.home"), None, Some(strip), body)
}

fn zones(chosen: Zone) -> Element {
    let chips: Vec<Element> = Zone::ALL
        .iter()
        .map(|zone| {
            let zone = *zone;
            let face = button(text(zone_label(zone)).label().no_wrap()).small();
            let face = match zone == chosen {
                true => face.primary(),
                false => face.secondary(),
            };
            face.on_press(move |bili: &mut Bili| bili.retab(Route::Home(HomeTab::Ranking(zone))))
                .any()
        })
        .collect();
    row_of(chips)
        .gap(Space::TIGHT)
        .wrap_items()
        .fill_width()
        .any()
}
