mod comments;
mod discover;
mod feeds;
pub(crate) mod grid;
mod illust;
mod notices;
mod novel;
mod user;

use pixiv_api::Work;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Pixiv;
use crate::nav::{Destination, Route};

const BAR: f32 = 56.0;
const MOST_CONTENT: f32 = 1400.0;

pub(crate) fn content_width(pixiv: &Pixiv) -> f32 {
    let view = pixiv.here();
    let room = view.size.width - crate::rail::width(view.is_wide()) - grid::PADDING * 2.0;
    room.clamp(240.0, MOST_CONTENT)
}

pub(crate) fn view(pixiv: &Pixiv) -> Element {
    let nav = &pixiv.here().nav;
    let route = nav.top().clone();
    let depth = nav.depth();
    let spot = match (depth, route.destination(pixiv.me_id())) {
        (1, Some(destination)) => Destination::ALL
            .iter()
            .position(|known| *known == destination)
            .unwrap_or(0),
        _ => 0,
    };
    page_stack((depth, spot), page(pixiv, &route).fill())
        .fill()
        .any()
}

fn page(pixiv: &Pixiv, route: &Route) -> Element {
    match route {
        Route::Home(_)
        | Route::Following { .. }
        | Route::Ranking { .. }
        | Route::Bookmarks { .. }
        | Route::Search(_)
        | Route::People(_)
        | Route::IllustSeries { .. }
        | Route::NovelSeries(_) => feeds::view(pixiv, route),
        Route::Discover(work) => discover::view(pixiv, *work),
        Route::Notifications => notices::view(pixiv),
        Route::Illust(illust) => illust::view(pixiv, *illust),
        Route::Novel(novel) => novel::view(pixiv, *novel),
        Route::User { user, tab } => user::view(pixiv, *user, *tab),
    }
}

pub(crate) fn bar(pixiv: &Pixiv, title: impl Into<Label>, trailing: Option<Element>) -> Element {
    let back = pixiv.here().nav.can_go_back().then(|| {
        button(icon(MaterialSymbol::ARROW_BACK).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Pixiv::back)
            .tooltip(tr!("pixiv.back"))
    });
    row! {
        back;
        text(title.into()).title().bold().no_wrap().grow(1.0).min_width(0.0);
        trailing;
        button(icon(MaterialSymbol::REFRESH).extent(Length::px(20.0)))
            .ghost()
            .icon_only()
            .on_press(Pixiv::refresh_top)
            .tooltip(tr!("pixiv.refresh"));
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::LOOSE, Space::TIGHT))
    .height(BAR)
    .fill_width()
    .any()
}

pub(crate) fn work_label(work: Work) -> Label {
    match work {
        Work::Illust => tr!("pixiv.work.illusts"),
        Work::Manga => tr!("pixiv.work.manga"),
        Work::Novel => tr!("pixiv.work.novels"),
    }
}

pub(crate) fn works_switch(
    works: &[Work],
    selected: Work,
    on_select: impl Fn(Work) -> Route + 'static,
) -> Element {
    let works = works.to_vec();
    let picked = works.iter().position(|work| *work == selected).unwrap_or(0);
    let chosen = works.clone();
    segmented(picked)
        .segments(works.iter().map(|work| work_label(*work)))
        .on_select(move |pixiv: &mut Pixiv, index: usize| {
            if let Some(work) = chosen.get(index) {
                pixiv.retab(on_select(*work));
            }
        })
        .any()
}

pub(crate) fn framed(
    pixiv: &Pixiv,
    title: impl Into<Label>,
    strip: Option<Element>,
    body: Element,
) -> Element {
    column! {
        bar(pixiv, title, None);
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
