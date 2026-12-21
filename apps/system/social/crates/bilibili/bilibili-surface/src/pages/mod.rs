mod comments;
mod dynamics;
pub(crate) mod grid;
mod home;
mod library;
mod live;
mod messages;
mod notices;
mod search;
mod user;
mod video;

pub(crate) use messages::preview;

use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Bili;
use crate::nav::{Destination, Route};

const BAR: f32 = 56.0;
const MOST_CONTENT: f32 = 1600.0;

pub(crate) fn content_width(bili: &Bili) -> f32 {
    let view = bili.here();
    let room = view.size.width - crate::rail::width(view.is_wide()) - grid::PADDING * 2.0;
    room.clamp(240.0, MOST_CONTENT)
}

pub(crate) fn view(bili: &Bili) -> Element {
    let nav = &bili.here().nav;
    let route = nav.top().clone();
    let depth = nav.depth();
    let spot = match (depth, route.destination()) {
        (1, Some(destination)) => Destination::ALL
            .iter()
            .position(|known| *known == destination)
            .unwrap_or(0),
        _ => 0,
    };
    page_stack((depth, spot), page(bili, &route).fill())
        .fill()
        .any()
}

fn page(bili: &Bili, route: &Route) -> Element {
    if route.needs_account() && !bili.is_signed_in() {
        return signed_out(bili);
    }
    match route {
        Route::Home(tab) => home::view(bili, *tab),
        Route::Live(tab) => live::list(bili, *tab),
        Route::Dynamics => dynamics::feed(bili),
        Route::Messages => messages::view(bili, None),
        Route::Chat(talker) => messages::view(bili, Some(*talker)),
        Route::Notices(kind) => notices::view(bili, *kind),
        Route::History => library::history(bili),
        Route::WatchLater => library::watch_later(bili),
        Route::Favorites(folder) => library::favorites(bili, *folder),
        Route::Downloads => crate::downloads::view(bili),
        Route::Search { query, kind, order } => search::view(bili, query, *kind, *order),
        Route::Video { bvid, part } => video::view(bili, bvid, part.unwrap_or(1)),
        Route::Room(room) => live::room(bili, *room),
        Route::User { mid, tab } => user::view(bili, *mid, *tab),
        Route::Dynamic(id) => dynamics::detail(bili, id),
    }
}

fn signed_out(_: &Bili) -> Element {
    container(
        column! {
            icon(MaterialSymbol::LOCK).extent(Length::px(40.0)).color(palette().text_muted);
            text(tr!("bilibili.notice.sign-in")).label().muted();
            button(text(tr!("bilibili.accounts.sign-in"))).primary().on_press(Bili::sign_in);
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center),
    )
    .center()
    .fill()
    .any()
}

pub(crate) fn bar(bili: &Bili, title: impl Into<Label>, trailing: Option<Element>) -> Element {
    let back = bili.here().nav.can_go_back().then(|| {
        button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Bili::back)
            .tooltip(tr!("bilibili.back"))
    });
    row! {
        back;
        text(title.into()).title().bold().no_wrap().grow(1.0).min_width(0.0);
        trailing;
        button(icon(MaterialSymbol::REFRESH).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Bili::refresh_top)
            .tooltip(tr!("bilibili.refresh"));
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::LOOSE, Space::TIGHT))
    .height(BAR)
    .fill_width()
    .any()
}

pub(crate) fn framed(
    bili: &Bili,
    title: impl Into<Label>,
    trailing: Option<Element>,
    strip: Option<Element>,
    body: Element,
) -> Element {
    column! {
        bar(bili, title, trailing);
        if let Some(strip) = strip {
            container(strip.fill_width())
                .padding(Inset::edges(Space::NONE, Space::LOOSE, Space::SNUG, Space::LOOSE))
                .fill_width();
        }
        rule();
        body.grow(1.0).fill_width();
    }
    .fill()
    .any()
}

pub(crate) fn tabs_strip(
    labels: Vec<Label>,
    picked: usize,
    choose: impl Fn(&mut Bili, usize) + 'static,
) -> Element {
    segmented(picked)
        .segments(labels)
        .on_select(move |bili: &mut Bili, index: usize| choose(bili, index))
        .any()
}

pub(crate) fn panel(content: impl View, padding: Space) -> Container {
    container(content)
        .padding(Inset::all(padding))
        .background(palette().surface)
        .radius(Corner::Panel)
}

pub(crate) fn loading() -> Element {
    container(spinner())
        .center()
        .padding(Inset::all(Space::LOOSE))
        .fill_width()
        .any()
}

pub(crate) fn failed(reason: String, retry: impl Fn(&mut Bili) + Clone + 'static) -> Element {
    column! {
        text(reason).caption().danger().align(TextAlign::Center).fill_width();
        button(text(tr!("bilibili.retry"))).secondary().on_press(move |bili: &mut Bili| retry(bili));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::all(Space::LOOSE))
    .fill_width()
    .any()
}
