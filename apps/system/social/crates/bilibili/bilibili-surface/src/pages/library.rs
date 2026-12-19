use bilibili_api::{FolderId, Source};
use rikka_app::prelude::*;
use social_surface::Loadable;

use super::grid::{self, Mode};
use crate::hub::Bili;
use crate::nav::Route;

pub(crate) fn history(bili: &Bili) -> Element {
    let body = grid::feed(
        bili,
        &Source::History,
        Mode::List,
        None,
        tr!("bilibili.history.empty"),
    );
    super::framed(bili, tr!("bilibili.nav.history"), None, None, body)
}

pub(crate) fn watch_later(bili: &Bili) -> Element {
    let body = grid::feed(
        bili,
        &Source::WatchLater,
        Mode::List,
        None,
        tr!("bilibili.later.empty"),
    );
    super::framed(bili, tr!("bilibili.nav.watch-later"), None, None, body)
}

pub(crate) fn favorites(bili: &Bili, folder: Option<FolderId>) -> Element {
    let folders = bili.here().feeds.seen().folders.clone();
    let strip = match &folders {
        Some(Loadable::Ready(folders)) => {
            let chips: Vec<Element> = folders
                .iter()
                .map(|known| {
                    let id = known.id;
                    let face = button(
                        text(format!("{} · {}", known.title, known.count))
                            .label()
                            .no_wrap(),
                    )
                    .small();
                    let face = match Some(id) == folder {
                        true => face.primary(),
                        false => face.secondary(),
                    };
                    face.on_press(move |bili: &mut Bili| bili.retab(Route::Favorites(Some(id))))
                        .any()
                })
                .collect();
            Some(
                row_of(chips)
                    .gap(Space::TIGHT)
                    .wrap_items()
                    .fill_width()
                    .any(),
            )
        }
        Some(Loadable::Failed(error)) => Some(super::failed(error.clone(), |bili: &mut Bili| {
            bili.here_mut().feeds.folders = None;
            bili.load_folders(None, true);
        })),
        _ => Some(super::loading()),
    };
    let body = match folder {
        Some(folder) => grid::feed(
            bili,
            &Source::Favorites(folder),
            Mode::Tiles,
            None,
            tr!("bilibili.favorites.empty"),
        ),
        None if folders
            .as_ref()
            .and_then(Loadable::ready)
            .is_some_and(Vec::is_empty) =>
        {
            status_page(MaterialSymbol::STAR, tr!("bilibili.favorites.none"))
                .fill()
                .any()
        }
        None => super::loading(),
    };
    super::framed(bili, tr!("bilibili.nav.favorites"), None, strip, body)
}
