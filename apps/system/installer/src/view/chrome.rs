use installer_sys::Mode;
use rikka_app::prelude::*;
use rikka_widgets::row;

use crate::art;
use crate::installer::{Installer, Power};
use crate::link::{Connection, Radio};
use crate::wording;

const BADGE: f32 = 32.0;
const STATUS_ICON: f32 = 20.0;

pub(super) fn bar(installer: &Installer) -> impl View {
    row! {
        image(art::icon())
            .fit(ImageFit::Cover)
            .size(Length::px(BADGE), Length::px(BADGE))
            .radius(CornerRadii::uniform(BADGE / 2.0));
        text(tr!("installer.brand")).heading().semibold();
        match installer.mode() {
            Mode::Live => None::<Badge>,
            Mode::Demo => Some(badge(tr!("installer.mode.demo")).tint(palette().accent)),
            Mode::DryRun => Some(badge(tr!("installer.mode.dry-run")).tint(palette().warning)),
        };
        spacer();
        language(installer);
        connection(installer);
        power(installer);
    }
    .gap(Space::SNUG)
    .align_items(Align::Center)
    .fill_width()
}

fn language(installer: &Installer) -> impl View {
    let locale = installer.answers().locale;
    let name = wording::language_name(&locale.language_tag(), locale.label);
    row! {
        icon(MaterialSymbol::LANGUAGE).extent(Length::px(STATUS_ICON)).color(palette().text_muted);
        motion::roll(name.clone(), text(name).label());
    }
    .gap(Space::TIGHT)
    .align_items(Align::Center)
}

fn connection(installer: &Installer) -> impl View {
    let networks = installer.link().networks();
    let (symbol, tooltip) = match (networks.connection(), networks.radio) {
        (Connection::Wired, _) => (MaterialSymbol::LAN, tr!("installer.network.wired")),
        (Connection::Joined(name), _) => (
            MaterialSymbol::WIFI,
            tr!("installer.network.joined", name = name),
        ),
        (Connection::Online, _) => (MaterialSymbol::PUBLIC, tr!("installer.network.online")),
        (Connection::Offline, Radio::Off) => {
            (MaterialSymbol::WIFI_OFF, tr!("installer.network.radio-off"))
        }
        (Connection::Offline, _) => (MaterialSymbol::CLOUD_OFF, tr!("installer.network.offline")),
    };
    icon(symbol)
        .extent(Length::px(STATUS_ICON))
        .color(match networks.online {
            true => palette().text,
            false => palette().warning,
        })
        .tooltip(tooltip)
}

fn power(installer: &Installer) -> impl View {
    let busy = installer.is_installing();
    let live = installer.mode().is_live();
    menu_button(
        icon(MaterialSymbol::POWER_SETTINGS_NEW).extent(Length::px(STATUS_ICON)),
        move || match live {
            true => vec![
                menu_item(tr!("installer.power.reboot"))
                    .icon(MaterialSymbol::RESTART_ALT)
                    .enabled(!busy)
                    .on_press(|installer: &mut Installer| installer.power(Power::Reboot)),
                menu_item(tr!("installer.power.off"))
                    .icon(MaterialSymbol::POWER_SETTINGS_NEW)
                    .enabled(!busy)
                    .on_press(|installer: &mut Installer| installer.power(Power::PowerOff)),
            ],
            false => vec![
                menu_item(tr!("installer.power.quit"))
                    .icon(MaterialSymbol::CLOSE)
                    .on_press(|installer: &mut Installer| installer.power(Power::PowerOff)),
            ],
        },
    )
    .ghost()
    .icon_only()
    .align_end()
    .tooltip(tr!("installer.power.title"))
}
