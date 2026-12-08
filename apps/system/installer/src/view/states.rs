use installer_sys::Blocker;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::{Installer, Power};
use crate::wording;

pub(super) fn probing() -> impl View {
    column! {
        spinner().extent(Length::px(40.0));
        text(tr!("installer.probing.title")).heading();
        text(tr!("installer.probing.detail")).muted().align(TextAlign::Center);
    }
    .gap(Space::ROOMY)
    .align_items(Align::Center)
    .justify(Justify::Center)
    .fill()
}

pub(super) fn unavailable(reason: &str) -> impl View {
    column! {
        status_page(MaterialSymbol::ERROR, tr!("installer.unavailable.title"))
            .tint(palette().danger);
        text(tr!("installer.unavailable.detail", reason = reason))
            .muted()
            .align(TextAlign::Center);
    }
    .gap(Space::ROOMY)
    .align_items(Align::Center)
    .justify(Justify::Center)
    .fill()
}

pub(super) fn blocked(installer: &Installer, blockers: &[Blocker]) -> impl View {
    let reasons = blockers.iter().map(|blocker| {
        row! {
            icon(MaterialSymbol::BLOCK).color(palette().danger);
            text(wording::blocker(blocker)).grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Start)
        .fill_width()
    });
    column! {
        status_page(MaterialSymbol::DESKTOP_ACCESS_DISABLED, tr!("installer.blocked.title"))
            .tint(palette().danger);
        text(tr!("installer.blocked.detail")).muted();
        column_of(reasons).gap(Space::SNUG).fill_width();
        spacer();
        row! {
            spacer();
            button(match installer.mode().is_live() {
                true => tr!("installer.power.off"),
                false => tr!("installer.power.quit"),
            })
            .primary()
            .on_press(|installer: &mut Installer| installer.power(Power::PowerOff));
        }
        .fill_width();
    }
    .gap(Space::ROOMY)
    .fill()
}
