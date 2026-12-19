use bilibili_api::{Mid, Space as UserSpace, SpaceOrder};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_surface::Loadable;

use super::grid::{self, Mode};
use super::tabs_strip;
use crate::cards::follow_button;
use crate::hub::Bili;
use crate::nav::{Route, UserTab};
use crate::{brand, pictures, wording};

const FACE: f32 = 72.0;

pub(crate) fn view(bili: &Bili, mid: Mid, tab: UserTab) -> Element {
    let route = Route::User { mid, tab };
    let Some(source) = route.source() else {
        return spacer().any();
    };
    let space = bili.here().feeds.seen().spaces.get(&mid).cloned();
    let title = space.as_ref().and_then(Loadable::ready).map_or_else(
        || tr!("bilibili.user.title").to_string(),
        |space| space.owner.name.clone(),
    );
    let head = match &space {
        Some(Loadable::Ready(space)) => header(bili, space),
        Some(Loadable::Failed(error)) => super::failed(error.clone(), move |bili: &mut Bili| {
            bili.here_mut().feeds.spaces.forget(&mid);
            bili.load_space(mid);
        }),
        _ => super::loading(),
    };
    let picked = match tab {
        UserTab::Videos(SpaceOrder::Newest) => 0,
        UserTab::Videos(SpaceOrder::Popular) => 1,
        UserTab::Dynamics => 2,
    };
    let tabs = tabs_strip(
        vec![
            tr!("bilibili.user.newest"),
            tr!("bilibili.user.popular"),
            tr!("bilibili.user.dynamics"),
        ],
        picked,
        move |bili: &mut Bili, index: usize| {
            let tab = match index {
                0 => UserTab::Videos(SpaceOrder::Newest),
                1 => UserTab::Videos(SpaceOrder::Popular),
                _ => UserTab::Dynamics,
            };
            bili.retab(Route::User { mid, tab });
        },
    );
    let head = column! {
        head;
        tabs;
    }
    .gap(Space::LOOSE)
    .fill_width()
    .any();
    let body = grid::feed(
        bili,
        &source,
        Mode::Tiles,
        Some(head),
        tr!("bilibili.user.nothing"),
    );
    super::framed(bili, title, None, None, body)
}

fn header(bili: &Bili, space: &UserSpace) -> Element {
    let mid = space.owner.mid;
    let counts = [
        tr!(
            "bilibili.user.fans",
            count = wording::count(space.fans).as_str()
        )
        .to_string(),
        tr!(
            "bilibili.user.following-count",
            count = wording::count(space.following_count).as_str()
        )
        .to_string(),
        tr!(
            "bilibili.user.likes",
            count = wording::count(space.likes).as_str()
        )
        .to_string(),
    ]
    .join(" · ");
    let live = space.live.clone().filter(|live| live.live);
    let messaging = bili.is_signed_in() && bili.me_id() != Some(mid);
    row! {
        pictures::face(&space.owner.face, &space.owner.name, FACE);
        column! {
            row! {
                text(space.owner.name.clone())
                    .heading()
                    .bold()
                    .color(if space.premium { brand::accent() } else { palette().text })
                    .no_wrap();
                text(format!("Lv{}", space.level)).caption().color(brand::link());
                if space.follows_me {
                    text(tr!("bilibili.user.follows-you")).caption().muted();
                }
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
            if let Some(verified) = space.verified.clone() {
                text(verified).caption().color(brand::link());
            }
            text(counts).caption().muted();
            if !space.sign.is_empty() {
                text(space.sign.clone()).label();
            }
        }
        .gap(Space::TIGHT)
        .grow(1.0)
        .min_width(0.0);
        if let Some(live) = live {
            button(row! {
                icon(MaterialSymbol::LIVE_TV).extent(Length::px(18.0));
                text(tr!("bilibili.user.live-now")).label();
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center))
            .secondary()
            .on_press(move |bili: &mut Bili| bili.go(Route::Room(live.room)));
        }
        if messaging {
            button(icon(MaterialSymbol::CHAT).extent(Length::px(18.0)))
                .secondary()
                .icon_only()
                .on_press(move |bili: &mut Bili| bili.go(Route::Chat(mid)))
                .tooltip(tr!("bilibili.user.message"));
        }
        follow_button(bili, mid, space.following);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
    .any()
}
