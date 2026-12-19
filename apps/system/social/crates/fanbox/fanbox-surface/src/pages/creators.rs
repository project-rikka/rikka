use rikka_app::prelude::*;
use rikka_widgets::column;

use super::cards::{creator_row, plan_row};
use super::{PADDING, content_width, framed};
use crate::hub::Fanbox;
use social_surface::Loadable;

pub(crate) fn view(fanbox: &Fanbox) -> Element {
    let feeds = fanbox.here().feeds.seen();
    let supported = match feeds.supported.get(&()) {
        Some(Loadable::Ready(plans)) if plans.is_empty() => {
            text(tr!("fanbox.creators.no-plans")).label().muted().any()
        }
        Some(Loadable::Ready(plans)) => column_of(
            plans
                .iter()
                .map(|plan| plan_row(fanbox, plan))
                .collect::<Vec<_>>(),
        )
        .gap(Space::SNUG)
        .fill_width()
        .any(),
        Some(Loadable::Failed(error)) => text(error.clone()).caption().danger().any(),
        _ => spinner().any(),
    };
    let followed = match feeds.followed.get(&()) {
        Some(Loadable::Ready(creators)) if creators.is_empty() => {
            text(tr!("fanbox.creators.none")).label().muted().any()
        }
        Some(Loadable::Ready(creators)) => column_of(
            creators
                .iter()
                .map(|creator| creator_row(fanbox, creator))
                .collect::<Vec<_>>(),
        )
        .gap(Space::SNUG)
        .fill_width()
        .any(),
        Some(Loadable::Failed(error)) => text(error.clone()).caption().danger().any(),
        _ => spinner().any(),
    };
    let width = content_width(fanbox).min(860.0);
    let body = scrollable(
        container(
            column! {
                text(tr!("fanbox.creators.plans")).title().bold();
                supported;
                text(tr!("fanbox.creators.following")).title().bold();
                followed;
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
    framed(fanbox, tr!("fanbox.nav.creators"), body)
}
