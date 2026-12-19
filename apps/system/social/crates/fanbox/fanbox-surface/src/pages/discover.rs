use rikka_app::prelude::*;
use rikka_widgets::column;

use super::cards::creator_row;
use super::{PADDING, content_width, framed};
use crate::hub::Fanbox;
use social_surface::Loadable;

pub(crate) fn view(fanbox: &Fanbox, query: Option<&str>) -> Element {
    let feeds = fanbox.here().feeds.seen();
    let creators = match query {
        Some(query) => match feeds.found.get(&query.to_owned()) {
            Some(Loadable::Ready(found)) => Loadable::Ready(found.creators.clone()),
            Some(Loadable::Failed(error)) => Loadable::Failed(error.clone()),
            _ => Loadable::Loading,
        },
        None => match feeds.recommended.get(&()) {
            Some(Loadable::Ready(creators)) => Loadable::Ready(creators.to_vec()),
            Some(Loadable::Failed(error)) => Loadable::Failed(error.clone()),
            _ => Loadable::Loading,
        },
    };
    let list = match creators {
        Loadable::Ready(creators) if creators.is_empty() => {
            text(tr!("fanbox.discover.nothing")).label().muted().any()
        }
        Loadable::Ready(creators) => column_of(
            creators
                .iter()
                .map(|creator| creator_row(fanbox, creator))
                .collect::<Vec<_>>(),
        )
        .gap(Space::SNUG)
        .fill_width()
        .any(),
        Loadable::Failed(error) => text(error).caption().danger().any(),
        Loadable::Loading => container(spinner())
            .center()
            .padding(Inset::all(Space::LOOSE))
            .fill_width()
            .any(),
    };
    let heading = match query {
        Some(query) => Label::from(tr!("fanbox.discover.results", query = query).to_string()),
        None => tr!("fanbox.discover.recommended"),
    };
    let width = content_width(fanbox).min(860.0);
    let body = scrollable(
        container(
            column! {
                search_field(&fanbox.here().search)
                    .placeholder(tr!("fanbox.discover.placeholder"))
                    .on_submit(Fanbox::submit_search)
                    .fill_width();
                text(heading).title().bold();
                motion::swap(query.map(str::to_owned), list);
            }
            .gap(Space::NORMAL)
            .width(width),
        )
        .align_x(Align::Center)
        .padding(Inset::all(PADDING))
        .fill_width(),
    )
    .place(&fanbox.here().page_place)
    .fill()
    .any();
    framed(fanbox, tr!("fanbox.nav.discover"), body)
}
