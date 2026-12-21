use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use social_kit::Signing;
use social_workspace::{PaneId, Shown};

use crate::rail::seats_of;
use crate::social::Social;

const WIDTH: f32 = 520.0;
const FACE: f32 = 32.0;

pub(crate) fn view(social: &Social, pane: PaneId) -> Element {
    let places = row! {
        place(pane, MaterialSymbol::INBOX, tr!("social.places.inbox"), Shown::Inbox(None));
        place(pane, MaterialSymbol::NOTIFICATIONS, tr!("social.places.alerts"), Shown::Alerts);
        place(pane, MaterialSymbol::BOOKMARKS, tr!("social.places.saved"), Shown::Saved);
    }
    .gap(Space::SNUG)
    .fill_width();
    let services: Vec<Element> = social
        .services
        .iter()
        .map(|surface| {
            let service = surface.service();
            let slug = service.slug;
            let accounts: Vec<Element> = seats_of(social, &**surface)
                .into_iter()
                .map(|seat| {
                    let presence = seat.presence;
                    let account = presence.account.clone();
                    button(
                        row! {
                            social_surface::pictures::face(presence.picture.as_deref(), &presence.name, FACE);
                            text(presence.name.clone()).label().medium().no_wrap();
                        }
                        .gap(Space::SNUG)
                        .align_items(Align::Center),
                    )
                    .secondary()
                    .on_press(move |social: &mut Social| {
                        social.focus_on(pane);
                        social.open_account(slug, account.clone(), false);
                    })
                    .any()
                })
                .collect();
            let guest = (service.signing == Signing::Optional
                && !social.guests.contains(slug))
            .then(|| {
                button(text(tr!("social.start.add-guest")))
                    .ghost()
                    .small()
                    .on_press(move |social: &mut Social| {
                        social.focus_on(pane);
                        social.add_guest(slug);
                    })
            });
            column! {
                row! {
                    icon(social_surface::mark(service))
                        .extent(Length::px(20.0))
                        .color(social_surface::accent(service));
                    text(service.name).label().semibold().grow(1.0);
                    guest;
                    button(text(tr!("social.start.add")))
                        .ghost()
                        .small()
                        .on_press(move |social: &mut Social| {
                            social.focus_on(pane);
                            social.sign_in(slug);
                        });
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
                row_of(accounts).gap(Space::SNUG).wrap_items().fill_width();
            }
            .gap(Space::SNUG)
            .fill_width()
            .any()
        })
        .collect();
    scrollable(
        container(
            column! {
                text(tr!("social.start.title")).title().bold();
                places;
                column_of(services).gap(Space::LOOSE).fill_width();
            }
            .gap(Space::LOOSE)
            .width(WIDTH),
        )
        .align_x(Align::Center)
        .padding(Inset::all(Space::WIDE))
        .fill_width(),
    )
    .fill()
    .any()
}

fn place(pane: PaneId, symbol: MaterialSymbol, label: Label, shown: Shown) -> Element {
    button(
        row! {
            icon(symbol).extent(Length::px(20.0));
            text(label).label().medium();
        }
        .gap(Space::SNUG)
        .align_items(Align::Center),
    )
    .secondary()
    .on_press(move |social: &mut Social| social.show(pane, shown.clone()))
    .grow(1.0)
    .any()
}
