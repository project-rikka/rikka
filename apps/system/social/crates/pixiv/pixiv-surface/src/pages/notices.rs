use pixiv_api::Notification;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::hub::Pixiv;
use crate::nav::Route;
use crate::{brand, format, pictures};
use social_surface::Loadable;

const FACE: f32 = 40.0;
const PICTURE: f32 = 56.0;

pub(crate) fn view(pixiv: &Pixiv) -> Element {
    let feeds = pixiv.here().feeds.seen();
    let body = match feeds.notices.get(&()) {
        Some(Loadable::Ready(page)) if page.items.is_empty() => motion::swap(
            "empty",
            status_page(
                MaterialSymbol::NOTIFICATIONS,
                tr!("pixiv.notifications.empty"),
            )
            .fill(),
        ),
        Some(Loadable::Ready(page)) => {
            let items = page.items.clone();
            let next = page.next.clone();
            let count = items.len() + usize::from(next.is_some());
            let list = lazy_column(count, move |slot| match items.get(slot.index) {
                Some(notification) => row_view(notification),
                None => {
                    let cursor = next.clone();
                    container(
                        button(text(tr!("pixiv.notifications.more")))
                            .ghost()
                            .on_press(move |pixiv: &mut Pixiv| {
                                if let Some(cursor) = cursor.clone() {
                                    pixiv.more_notices(cursor);
                                }
                            }),
                    )
                    .center()
                    .padding(Inset::all(Space::NORMAL))
                    .fill_width()
                    .any()
                }
            })
            .estimate(72.0)
            .named(|index| index as u64)
            .padding(Inset::xy(Space::LOOSE, Space::SNUG))
            .fill();
            motion::swap("list", list)
        }
        Some(Loadable::Failed(error)) => motion::swap(
            "error",
            status_page(MaterialSymbol::ERROR, error.clone())
                .tint(palette().danger)
                .action(
                    button(text(tr!("pixiv.retry")))
                        .secondary()
                        .on_press(Pixiv::refresh_top),
                )
                .fill(),
        ),
        Some(Loadable::Loading) | None => {
            motion::swap("loading", container(spinner()).center().fill())
        }
    };
    super::framed(pixiv, tr!("pixiv.nav.notifications"), None, body)
}

fn row_view(notification: &Notification) -> Element {
    let target = notification.target.clone();
    let group = notification.group.clone();
    let id = notification.id;
    let picture = notification
        .picture
        .as_deref()
        .map(|url| crate::pictures::framed(Some(url), PICTURE, PICTURE, 6.0, false));
    let dot = notification.unread.then(|| {
        container(spacer())
            .size(Length::px(8.0), Length::px(8.0))
            .radius(4.0)
            .background(brand::accent())
    });
    let body = row! {
        dot;
        pictures::face(notification.face.as_deref(), "", FACE);
        column! {
            text(notification.text.text().to_owned()).label();
            text(format::since(notification.at)).caption().muted();
            if let Some(group) = group {
                button(text(group).caption().color(brand::accent()))
                    .ghost()
                    .small()
                    .on_press(move |pixiv: &mut Pixiv| pixiv.expand_notice(id));
            }
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
        picture;
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::SNUG, Space::SNUG))
    .fill_width();
    container(body)
        .radius(Corner::Panel)
        .on_press(move |pixiv: &mut Pixiv| {
            if let Some(target) = target.clone() {
                pixiv.open(Route::from_address(target, pixiv.me_id()));
            }
        })
        .fill_width()
        .any()
}
