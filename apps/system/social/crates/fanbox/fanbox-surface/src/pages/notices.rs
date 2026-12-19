use fanbox_api::Notice;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use super::{failure, framed, waiting};
use crate::format;
use crate::hub::Fanbox;
use crate::nav::Route;
use social_surface::Loadable;

const PICTURE: f32 = 56.0;

pub(crate) fn view(fanbox: &Fanbox) -> Element {
    let body = match fanbox.here().feeds.seen().notices.get(&()) {
        Some(Loadable::Ready(page)) if page.items.is_empty() => motion::swap(
            "empty",
            status_page(
                MaterialSymbol::NOTIFICATIONS,
                tr!("fanbox.notifications.empty"),
            )
            .fill(),
        ),
        Some(Loadable::Ready(page)) => {
            let items = page.items.clone();
            let list = lazy_column(items.len(), move |slot| row_view(&items[slot.index]))
                .estimate(72.0)
                .padding(Inset::xy(Space::LOOSE, Space::SNUG))
                .fill();
            motion::swap("list", list)
        }
        Some(Loadable::Failed(error)) => failure(error),
        _ => waiting(),
    };
    framed(fanbox, tr!("fanbox.nav.notifications"), body)
}

fn row_view(notice: &Notice) -> Element {
    let target = notice.target.clone();
    let picture = notice
        .picture
        .as_deref()
        .and_then(social_surface::pictures::fetched)
        .map(|bytes| {
            container(image(bytes).fit(ImageFit::Cover).fill())
                .size(Length::px(PICTURE), Length::px(PICTURE))
                .radius(6.0)
                .clip_content()
        });
    container(
        row! {
            column! {
                text(notice.title.clone()).label().semibold();
                text(notice.detail.clone()).caption().muted();
                text(format::since(notice.at)).caption().muted();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            picture;
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::all(Space::SNUG))
        .fill_width(),
    )
    .radius(Corner::Panel)
    .on_press(move |fanbox: &mut Fanbox| {
        if let Some(target) = target.clone() {
            fanbox.open(Route::from_address(target));
        }
    })
    .fill_width()
    .any()
}
