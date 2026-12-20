use ade_mcp::{Server, ServerConfigError, ServerStatus, Transport};
use rikka_widgets::{column, row};

use crate::prelude::*;
use crate::servers::offered::Offered;
use crate::servers::offers::offers;
use crate::servers::state::Servers;
use crate::servers::{Titled, glyph};

const GLYPH: f32 = 18.0;
const CHEVRON: f32 = 16.0;
const DOT: f32 = 8.0;
const NAME: f32 = 0.4;

enum CardState<'a> {
    Off,
    Wrong(Label),
    Overridden(Label),
    Untried,
    Signing,
    Locked,
    Wanting(&'a [String]),
    Failed(&'a str),
    Reached(&'a ServerStatus),
}

pub(crate) fn card(server: &Server, servers: &Servers, titled: Titled) -> impl View {
    let name = server.name();
    let status = card_state(server, servers, titled);

    column! {
        heading(server, colour(&status), servers, titled);
        text(server.transport().to_string()).caption().muted().no_wrap();
        motion::swap(
            status_key(&status),
            match &status {
                CardState::Reached(standing) => connected_row(name, standing, servers).any(),
                CardState::Locked => signing(name, false).any(),
                CardState::Signing => signing(name, true).any(),
                CardState::Wanting(wanted) => wanting(name, wanted, servers).any(),
                other => text(status_label(other)).caption().color(colour(other)).any(),
            },
        );
    }
    .gap(Space::TIGHT)
    .fill_width()
}

fn connected_row(name: &str, standing: &ServerStatus, servers: &Servers) -> Flex {
    let offered: Vec<(Offered, usize, bool)> = Offered::ALL
        .into_iter()
        .map(|kind| (kind, kind.count(standing), servers.is_unfolded(name, kind)))
        .filter(|(_, count, _)| *count > 0)
        .collect();
    column! {
        if let Some(title) = standing.title() {
            text(title.to_owned()).caption().muted();
        }
        if offered.is_empty() {
            text(tr!("chat.servers.toolless")).caption().color(palette().success);
        } else {
            row_of(offered.iter().map(|(kind, count, unfolded)| {
                unfolding(name, *kind, *count, *unfolded).any()
            }))
            .gap(Space::SNUG)
            .wrap_items();
            for (kind, _, unfolded) in &offered {
                if *unfolded {
                    motion::unfold((name.to_owned(), *kind), offers(&kind.listed(standing)));
                }
            }
        }
    }
    .gap(Space::TIGHT)
    .fill_width()
}

fn card_state<'a>(server: &Server, servers: &'a Servers, titled: Titled) -> CardState<'a> {
    if server.is_disabled() {
        return CardState::Off;
    }
    if let Some(nonsense) = server.config_error() {
        return CardState::Wrong(wrong(nonsense));
    }
    let Some(standing) = servers.standing(server.name()) else {
        return CardState::Untried;
    };
    if let Some(place) = standing.place()
        && place != servers.place().name()
    {
        return CardState::Overridden(tr!(
            "chat.servers.overridden",
            scope = &titled(place).to_string()
        ));
    }
    if servers.is_signing_in(server.name()) {
        return CardState::Signing;
    }
    if standing.needs_sign_in() {
        return CardState::Locked;
    }
    if !standing.wanted_secrets().is_empty() {
        return CardState::Wanting(standing.wanted_secrets());
    }
    match standing.error() {
        Some(trouble) => CardState::Failed(trouble),
        None if standing.is_started() => CardState::Reached(standing),
        None => CardState::Off,
    }
}

fn status_key(status: &CardState<'_>) -> u8 {
    match status {
        CardState::Off => 0,
        CardState::Wrong(_) => 1,
        CardState::Overridden(_) => 2,
        CardState::Untried => 3,
        CardState::Signing => 4,
        CardState::Locked => 5,
        CardState::Failed(_) => 6,
        CardState::Reached(_) => 7,
        CardState::Wanting(_) => 8,
    }
}

fn colour(status: &CardState<'_>) -> Color {
    let palette = palette();
    match status {
        CardState::Off | CardState::Untried | CardState::Overridden(_) => palette.text_muted,
        CardState::Wrong(_) | CardState::Failed(_) => palette.danger,
        CardState::Locked | CardState::Signing | CardState::Wanting(_) => palette.warning,
        CardState::Reached(_) => palette.success,
    }
}

fn status_label(status: &CardState<'_>) -> Label {
    match status {
        CardState::Off => tr!("chat.servers.off"),
        CardState::Untried => tr!("chat.servers.untried"),
        CardState::Wrong(message) | CardState::Overridden(message) => message.clone(),
        CardState::Failed(trouble) => Label::from(*trouble),
        CardState::Locked => tr!("chat.servers.locked"),
        CardState::Signing => tr!("chat.servers.signing"),
        CardState::Wanting(wanted) => tr!("chat.servers.wanting", names = &wanted.join(", ")),
        CardState::Reached(standing) => Offered::Tools.counted(standing.tool_count()),
    }
}

fn heading(server: &Server, colour: Color, servers: &Servers, titled: Titled) -> impl View {
    let switching = server.name().to_owned();
    let editing = server.name().to_owned();
    let items = menu_items(server, servers, titled);

    row! {
        container(spacer())
            .background(colour)
            .radius(DOT / 2.0)
            .width(DOT)
            .height(DOT);
        text(server.name()).label().medium();
        text(server.transport().kind()).caption().muted().grow(1.0);
        switch(!server.is_disabled())
            .control_size(ControlSize::Small)
            .on_toggle(move |servers: &mut Servers, on: bool| servers.enable(&switching, on));
        glyph(MaterialSymbol::EDIT)
            .enabled(!servers.is_drafting())
            .on_press(move |servers: &mut Servers| servers.edit(&editing))
            .tooltip(tr!("chat.servers.edit"));
        menu_button(
            icon(MaterialSymbol::MORE_VERT)
                .extent(Length::px(GLYPH))
                .color(palette().text_muted),
            move || items.clone(),
        )
        .ghost()
        .icon_only()
        .small()
        .align_end();
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

fn unfolding(name: &str, offered: Offered, count: usize, unfolded: bool) -> impl View {
    let folding = name.to_owned();
    let colour = palette().success;
    button(
        row! {
            text(offered.counted(count))
                .caption()
                .color(colour);
            expand_chevron(unfolded, CHEVRON, colour);
        }
        .gap(Space::HAIR)
        .align_items(Align::Center),
    )
    .ghost()
    .small()
    .on_press(move |servers: &mut Servers| servers.unfold(&folding, offered))
}

fn signing(name: &str, waiting: bool) -> impl View {
    let signing = name.to_owned();
    row! {
        text(match waiting {
            true => tr!("chat.servers.signing"),
            false => tr!("chat.servers.locked"),
        })
        .caption()
        .color(palette().warning)
        .grow(1.0);
        button(text(tr!("chat.servers.sign-in")).caption())
            .secondary()
            .small()
            .loading(waiting)
            .enabled(!waiting)
            .on_press(move |servers: &mut Servers| servers.sign_in(&signing));
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

fn wanting(server: &str, wanted: &[String], servers: &Servers) -> impl View {
    column! {
        text(tr!("chat.servers.wanting", names = &wanted.join(", ")))
            .caption()
            .color(palette().warning);
        for name in wanted {
            if let Some(value) = servers.entering(server, name) {
                row! {
                    text(name.clone())
                        .caption()
                        .medium()
                        .width(Length::portion(NAME));
                    text_field(value)
                        .placeholder(tr!("chat.servers.value-hint"))
                        .control_size(ControlSize::Small)
                        .secret(true)
                        .on_submit(acting(server, Servers::enter_secrets))
                        .grow(1.0);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
            }
        }
        row! {
            spacer().grow(1.0);
            button(text(tr!("chat.servers.keep-secrets")).caption())
                .secondary()
                .small()
                .on_press(acting(server, Servers::enter_secrets));
        }
        .fill_width();
    }
    .gap(Space::TIGHT)
    .fill_width()
}

fn acting(name: &str, act: fn(&mut Servers, &str)) -> impl Fn(&mut Servers) + 'static {
    let name = name.to_owned();
    move |servers| act(servers, &name)
}

fn carrying(name: &str, to: usize, moving: bool) -> impl Fn(&mut Servers) + 'static {
    let name = name.to_owned();
    move |servers| servers.carry(&name, to, moving)
}

fn menu_items(server: &Server, servers: &Servers, titled: Titled) -> Vec<MenuItem> {
    let name = server.name();
    let carriable = servers.carriable(name);
    let mut items = Vec::new();
    for (at, place) in servers.places().iter().enumerate() {
        if at == servers.scope() {
            continue;
        }
        let scope = titled(place.name()).to_string();
        let carries = carriable.contains(&at);
        items.push(
            menu_item(tr!("chat.servers.move", scope = &scope))
                .icon(MaterialSymbol::DRIVE_FILE_MOVE)
                .enabled(carries)
                .on_press(carrying(name, at, true)),
        );
        items.push(
            menu_item(tr!("chat.servers.copy", scope = &scope))
                .icon(MaterialSymbol::CONTENT_COPY)
                .enabled(carries)
                .on_press(carrying(name, at, false)),
        );
    }
    if matches!(server.transport(), Transport::Http(_)) {
        items.push(match servers.is_signed_in(name) {
            true => menu_item(tr!("chat.servers.sign-out"))
                .icon(MaterialSymbol::LOGOUT)
                .on_press(acting(name, Servers::sign_out)),
            false => menu_item(tr!("chat.servers.sign-in"))
                .icon(MaterialSymbol::LOGIN)
                .on_press(acting(name, Servers::sign_in)),
        });
    }
    if !server.is_disabled() {
        items.push(
            menu_item(tr!("chat.servers.reconnect"))
                .icon(MaterialSymbol::REFRESH)
                .on_press(acting(name, Servers::reconnect)),
        );
    }
    items.push(menu_separator());
    items.push(
        menu_item(tr!("chat.servers.remove"))
            .icon(MaterialSymbol::DELETE)
            .on_press(acting(name, Servers::remove)),
    );
    items
}

fn wrong(nonsense: ServerConfigError) -> Label {
    match nonsense {
        ServerConfigError::MissingName => tr!("chat.servers.nameless"),
        ServerConfigError::MissingCommand => tr!("chat.servers.commandless"),
        ServerConfigError::MissingUrl => tr!("chat.servers.urlless"),
        _ => tr!("chat.servers.unwebbed"),
    }
}
