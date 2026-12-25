use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_widgets::column;
use social_kit::{Connection, Presence, Service, Signing, Unread};
use social_surface::Surface;
use social_workspace::{SeatId, Shown};

use crate::social::{RAIL, Social};

const ITEM: f32 = 52.0;
const FACE: f32 = 36.0;
const GLYPH: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Inbox,
    Alerts,
    Saved,
}

const PLACES: [Place; 3] = [Place::Inbox, Place::Alerts, Place::Saved];

impl Place {
    fn symbol(self) -> MaterialSymbol {
        match self {
            Place::Inbox => MaterialSymbol::INBOX,
            Place::Alerts => MaterialSymbol::NOTIFICATIONS,
            Place::Saved => MaterialSymbol::BOOKMARKS,
        }
    }

    fn label(self) -> Label {
        match self {
            Place::Inbox => tr!("social.places.inbox"),
            Place::Alerts => tr!("social.places.alerts"),
            Place::Saved => tr!("social.places.saved"),
        }
    }

    fn shown(self) -> Shown {
        match self {
            Place::Inbox => Shown::Inbox(None),
            Place::Alerts => Shown::Alerts,
            Place::Saved => Shown::Saved,
        }
    }

    fn holds(self, shown: &Shown) -> bool {
        self.shown().is_place_of(shown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Holder {
    Account,
    Guest,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Seat {
    pub(crate) service: &'static Service,
    pub(crate) presence: Presence,
    pub(crate) holder: Holder,
}

impl Seat {
    fn id(&self) -> SeatId {
        SeatId {
            service: self.service.slug.to_owned(),
            account: self.presence.account.clone(),
        }
    }
}

pub(crate) fn seats_of(social: &Social, surface: &dyn Surface) -> Vec<Seat> {
    let service = surface.service();
    let presences = surface.presences();
    if presences.is_empty() && social.guests.contains(service.slug) {
        return vec![Seat {
            service,
            presence: guest(service),
            holder: Holder::Guest,
        }];
    }
    presences
        .into_iter()
        .map(|presence| Seat {
            service,
            presence,
            holder: Holder::Account,
        })
        .collect()
}

fn guest(service: &Service) -> Presence {
    Presence {
        account: None,
        name: service.name.to_owned(),
        picture: None,
        unread: Unread::default(),
        connection: Connection::Linked,
    }
}

fn seats(social: &Social) -> Vec<Seat> {
    let listed = social
        .services
        .iter()
        .flat_map(|surface| seats_of(social, &**surface))
        .collect();
    social.seats.arrange(listed, Seat::id)
}

pub(crate) fn view(social: &Social) -> Element {
    let shown = social.shown(social.focus());
    let counts = [social.unread_threads(), social.unseen_alerts(), 0];
    let places = lazy_column(PLACES.len(), move |slot| {
        let place = PLACES[slot.index];
        context_area(
            tile(
                icon(place.symbol())
                    .extent(Length::px(GLYPH))
                    .color(palette().text)
                    .any(),
                counts[slot.index],
                true,
            ),
            move || {
                vec![open_beside(move |social: &mut Social| {
                    social.show_place(place.shown(), true)
                })]
            },
        )
        .tooltip(Tooltip::new(place.label()).side(TooltipSide::After))
    })
    .uniform(Length::px(ITEM))
    .selected(PLACES.iter().position(|place| place.holds(&shown)))
    .lit(true)
    .on_select(|social: &mut Social, index: usize| {
        if let Some(place) = PLACES.get(index) {
            social.show_place(place.shown(), false);
        }
    })
    .height(ITEM * PLACES.len() as f32)
    .fill_width();
    let seats = Rc::new(seats(social));
    let chosen = seat_shown(social, &seats, &shown);
    let listed = Rc::clone(&seats);
    let moving = Rc::clone(&seats);
    let count = seats.len();
    let accounts = lazy_column(count, move |slot| seat_tile(&listed[slot.index]))
        .uniform(Length::px(ITEM))
        .selected(chosen)
        .lit(true)
        .named({
            let named = Rc::clone(&seats);
            move |index| {
                named.get(index).map_or(0, |seat| {
                    rikka_ui::hash_of((seat.service.slug, &seat.presence.account))
                })
            }
        })
        .on_select(move |social: &mut Social, index: usize| {
            if let Some(seat) = seats.get(index) {
                social.open_account(seat.service.slug, seat.presence.account.clone(), false);
            }
        })
        .reorders(move |index| Some(Lift::new(index..index + 1, 0..=count)))
        .on_reorder(move |social: &mut Social, reordered: Reordered| {
            let shown: Vec<SeatId> = moving.iter().map(Seat::id).collect();
            social.move_seats(&shown, reordered);
        })
        .grow(1.0)
        .fill_width();
    column! {
        places;
        divider();
        accounts;
        add_account(social);
        quiet(social);
        settings(social);
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
    .padding(Inset::xy(Space::TIGHT, Space::SNUG))
    .width(RAIL)
    .fill_height()
    .background(palette().background)
    .any()
}

fn seat_shown(social: &Social, seats: &[Seat], shown: &Shown) -> Option<usize> {
    let Shown::Service { service, view } = shown else {
        return None;
    };
    let account = social
        .surface(service)
        .and_then(|surface| surface.account(*view));
    seats.iter().position(|seat| {
        seat.service.slug == *service
            && (seat.presence.account == account || seat.presence.account.is_none())
    })
}

fn divider() -> Element {
    container(spacer())
        .background(palette().outline)
        .radius(1.0)
        .size(Length::px(32.0), Length::px(2.0))
        .any()
}

fn tile(face: Element, count: u32, lit: bool) -> Element {
    let marked = match count {
        0 => face,
        count => badged(face, count_badge(count)),
    };
    container(marked)
        .center()
        .opacity(if lit { 1.0 } else { 0.5 })
        .size(Length::FILL, Length::px(ITEM))
        .any()
}

fn open_beside(open: impl Fn(&mut Social) + 'static) -> MenuItem {
    menu_item(tr!("social.rail.open-beside"))
        .icon(MaterialSymbol::VERTICAL_SPLIT)
        .on_press(open)
}

fn seat_tile(seat: &Seat) -> Element {
    let presence = &seat.presence;
    let pictured = social_surface::pictures::marked_face(
        seat.service,
        presence.picture.as_deref(),
        &presence.name,
        FACE,
    );
    let count = match presence.connection {
        Connection::Failed => 0,
        Connection::Linked | Connection::Connecting => match presence.unread.mentions {
            0 => presence.unread.count,
            mentions => mentions,
        },
    };
    let service = seat.service.slug;
    let holder = seat.holder;
    let beside = presence.account.clone();
    let forgotten = presence.account.clone();
    context_area(
        tile(
            pictured.any(),
            count,
            presence.connection == Connection::Linked,
        ),
        move || {
            let beside = beside.clone();
            let mut items = vec![open_beside(move |social: &mut Social| {
                social.open_account(service, beside.clone(), true)
            })];
            let leaving = match (holder, forgotten.clone()) {
                (Holder::Guest, _) => Some(
                    menu_item(tr!("social.rail.remove-guest"))
                        .icon(MaterialSymbol::CLOSE)
                        .on_press(move |social: &mut Social| social.remove_guest(service)),
                ),
                (Holder::Account, Some(account)) => Some(
                    menu_item(tr!("social.rail.sign-out"))
                        .icon(MaterialSymbol::LOGOUT)
                        .on_press(move |social: &mut Social| {
                            social.forget_account(service, account.clone())
                        }),
                ),
                (Holder::Account, None) => None,
            };
            if let Some(leaving) = leaving {
                items.push(menu_separator());
                items.push(leaving);
            }
            items
        },
    )
    .tooltip(
        Tooltip::new(format!("{} \u{b7} {}", presence.name, seat.service.name))
            .side(TooltipSide::After),
    )
    .any()
}

fn add_account(social: &Social) -> Element {
    let services: Vec<&'static Service> = social
        .services
        .iter()
        .map(|surface| surface.service())
        .collect();
    menu_button(
        icon(MaterialSymbol::PERSON_ADD).extent(Length::px(GLYPH)),
        move || {
            services
                .iter()
                .map(|service| {
                    let slug = service.slug;
                    let item = menu_item(service.name).icon(social_surface::mark(service));
                    match service.signing {
                        Signing::Required => {
                            item.on_press(move |social: &mut Social| social.sign_in(slug))
                        }
                        Signing::Optional => item.items([
                            menu_item(tr!("social.rail.sign-in"))
                                .icon(MaterialSymbol::LOGIN)
                                .on_press(move |social: &mut Social| social.sign_in(slug)),
                            menu_item(tr!("social.rail.add-guest"))
                                .icon(MaterialSymbol::PUBLIC)
                                .on_press(move |social: &mut Social| social.add_guest(slug)),
                        ]),
                    }
                })
                .collect()
        },
    )
    .ghost()
    .icon_only()
    .indicator(false)
    .tooltip(Tooltip::new(tr!("social.rail.add-account")).side(TooltipSide::After))
    .any()
}

fn settings(social: &Social) -> Element {
    let shown = social.shown(social.focus()) == Shown::Settings;
    button(
        icon(MaterialSymbol::SETTINGS)
            .extent(Length::px(GLYPH))
            .color(match shown {
                true => palette().accent,
                false => palette().text,
            }),
    )
    .ghost()
    .icon_only()
    .on_press(|social: &mut Social| social.show_place(Shown::Settings, false))
    .tooltip(Tooltip::new(tr!("social.rail.settings")).side(TooltipSide::After))
    .any()
}

fn quiet(social: &Social) -> Element {
    let quiet = *social.quiet;
    button(
        icon(match quiet {
            true => MaterialSymbol::DO_NOT_DISTURB_ON,
            false => MaterialSymbol::NOTIFICATIONS_ACTIVE,
        })
        .extent(Length::px(GLYPH)),
    )
    .ghost()
    .icon_only()
    .on_press(Social::toggle_quiet)
    .tooltip(
        Tooltip::new(match quiet {
            true => tr!("social.rail.quiet-off"),
            false => tr!("social.rail.quiet-on"),
        })
        .side(TooltipSide::After),
    )
    .any()
}
