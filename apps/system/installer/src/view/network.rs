use rikka_app::prelude::*;
use rikka_network::Bars;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::link::{Connection, Joining, Radio};
use crate::view::fields;

pub(super) fn page(installer: &Installer) -> impl View {
    let link = installer.link();
    let networks = link.networks();
    let status = match networks.connection() {
        Connection::Wired => fields::notice(
            MaterialSymbol::LAN,
            palette().success,
            tr!("installer.network.wired"),
        )
        .any(),
        Connection::Joined(name) => fields::notice(
            MaterialSymbol::CHECK_CIRCLE,
            palette().success,
            tr!("installer.network.joined", name = name),
        )
        .any(),
        Connection::Online => fields::notice(
            MaterialSymbol::CHECK_CIRCLE,
            palette().success,
            tr!("installer.network.online"),
        )
        .any(),
        Connection::Offline => fields::notice(
            MaterialSymbol::CLOUD_OFF,
            palette().warning,
            tr!("installer.network.needed"),
        )
        .any(),
    };
    let unavailable = link.unavailable_reason().map(|reason| {
        fields::notice(
            MaterialSymbol::ERROR,
            palette().danger,
            tr!("installer.network.unavailable", reason = reason),
        )
    });
    column! {
        motion::swap(("network-status", networks.online), status);
        collapsible(unavailable).fill_width();
        container(wireless(installer)).grow(1.0).fill_width();
    }
    .gap(Space::ROOMY)
    .fill()
}

fn wireless(installer: &Installer) -> Element {
    let link = installer.link();
    let networks = link.networks();
    match networks.radio {
        Radio::Missing => text(tr!("installer.network.no-radio")).muted().any(),
        Radio::Off => fields::toggle(
            tr!("installer.network.wifi"),
            Some(tr!("installer.network.radio-off")),
            false,
            Installer::use_wireless,
        )
        .any(),
        Radio::On => {
            let chosen = link.chosen().map(|point| point.id.clone());
            let selected = networks
                .points
                .iter()
                .position(|point| Some(&point.id) == chosen.as_ref());
            let points = list(networks.points.iter().map(|point| {
                let mut item = list_item(point.name.as_str()).icon(strength(point.bars));
                if point.joined {
                    item = item.tag(tr!("installer.network.connected"), palette().success);
                } else if point.secure {
                    item = item.trailing(tr!("installer.network.secured"));
                }
                item
            }))
            .selected(selected)
            .on_select(Installer::choose_network)
            .grow(1.0)
            .fill_width();
            column! {
                fields::labeled(tr!("installer.network.wifi"), points, None)
                    .grow(1.0)
                    .fill_width();
                collapsible(link.chosen().filter(|point| !point.joined).map(|_| join(installer)))
                    .fill_width();
            }
            .gap(Space::ROOMY)
            .fill()
            .any()
        }
    }
}

fn join(installer: &Installer) -> impl View {
    let link = installer.link();
    let connecting = matches!(link.joining(), Some(Joining::Connecting(_)));
    let refused = match link.joining() {
        Some(Joining::Refused { reason, .. }) => {
            Some(tr!("installer.network.refused", reason = reason.as_str()))
        }
        _ => None,
    };
    let detail = match link.needs_passphrase() {
        true => fields::labeled(
            tr!("installer.network.passphrase"),
            row! {
                fields::secret_input(installer, link.passphrase())
                    .on_change(|| {})
                    .on_submit(Installer::join_network)
                    .enabled(!connecting);
                fields::reveal(installer);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
            refused,
        )
        .grow(1.0)
        .any(),
        false => collapsible(refused.map(|reason| text(reason).caption().color(palette().danger)))
            .grow(1.0)
            .any(),
    };
    row! {
        detail;
        button(tr!("installer.network.join"))
            .primary()
            .loading(connecting)
            .on_press(Installer::join_network);
    }
    .gap(Space::NORMAL)
    .align_items(Align::End)
    .fill_width()
}

fn strength(bars: Bars) -> MaterialSymbol {
    match bars {
        Bars::One => MaterialSymbol::NETWORK_WIFI_1_BAR,
        Bars::Two => MaterialSymbol::NETWORK_WIFI_2_BAR,
        Bars::Three => MaterialSymbol::NETWORK_WIFI_3_BAR,
        Bars::Four => MaterialSymbol::SIGNAL_WIFI_4_BAR,
    }
}
