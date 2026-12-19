mod cards;
mod creator;
mod creators;
mod discover;
mod feed;
mod notices;
mod post;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Fanbox;
use crate::nav::{Destination, Route};

const BAR: f32 = 56.0;
pub(crate) const PADDING: f32 = 24.0;
const MOST_CONTENT: f32 = 1200.0;

pub(crate) fn content_width(fanbox: &Fanbox) -> f32 {
    let view = fanbox.here();
    let room = view.size.width - crate::rail::width(view.is_wide()) - PADDING * 2.0;
    room.clamp(240.0, MOST_CONTENT)
}

pub(crate) fn view(fanbox: &Fanbox) -> Element {
    let nav = &fanbox.here().nav;
    let route = nav.top().clone();
    let depth = nav.depth();
    let spot = match (depth, route.destination()) {
        (1, Some(destination)) => Destination::ALL
            .iter()
            .position(|known| *known == destination)
            .unwrap_or(0),
        _ => 0,
    };
    page_stack((depth, spot), page(fanbox, &route).fill())
        .fill()
        .any()
}

fn page(fanbox: &Fanbox, route: &Route) -> Element {
    match route {
        Route::Home => feed::view(fanbox, fanbox_client::Feed::Home, tr!("fanbox.nav.home")),
        Route::Supporting => feed::view(
            fanbox,
            fanbox_client::Feed::Supporting,
            tr!("fanbox.nav.supporting"),
        ),
        Route::Creators => creators::view(fanbox),
        Route::Discover(query) => discover::view(fanbox, query.as_deref()),
        Route::Notifications => notices::view(fanbox),
        Route::Creator { id, tab } => creator::view(fanbox, id, *tab),
        Route::Post { id, .. } => post::view(fanbox, id),
    }
}

pub(crate) fn framed(fanbox: &Fanbox, title: impl Into<Label>, body: Element) -> Element {
    let back = fanbox.here().nav.can_go_back().then(|| {
        button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Fanbox::back)
            .tooltip(tr!("fanbox.back"))
    });
    column! {
        row! {
            back;
            text(title.into()).title().bold().no_wrap().grow(1.0).min_width(0.0);
            button(icon(MaterialSymbol::REFRESH).extent(Length::px(20.0)))
                .ghost()
                .icon_only()
                .on_press(Fanbox::refresh_top)
                .tooltip(tr!("fanbox.refresh"));
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .padding(Inset::xy(Space::LOOSE, Space::TIGHT))
        .height(BAR)
        .fill_width();
        rule();
        body.grow(1.0).fill_width();
    }
    .fill()
    .any()
}

pub(crate) fn waiting() -> Element {
    motion::swap("waiting", container(spinner()).center().fill())
}

pub(crate) fn failure(error: &str) -> Element {
    motion::swap(
        "failure",
        status_page(MaterialSymbol::ERROR, error.to_owned())
            .tint(palette().danger)
            .action(
                button(text(tr!("fanbox.retry")))
                    .secondary()
                    .on_press(Fanbox::refresh_top),
            )
            .fill(),
    )
}
