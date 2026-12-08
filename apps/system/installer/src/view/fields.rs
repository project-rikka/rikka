use installer_core::Topic;
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::wording;

pub(super) const FIELD_WIDTH: f32 = 340.0;

pub(super) fn labeled(
    label: impl Into<Label>,
    control: impl View,
    problem: Option<Label>,
) -> rikka_widgets::Flex {
    column! {
        text(label.into()).caption().muted();
        control;
        collapsible(problem.map(|problem| {
            text(problem).caption().color(palette().danger)
        }))
        .fill_width();
    }
    .gap(Space::TIGHT)
}

pub(super) fn problem(installer: &Installer, topic: Topic) -> Option<Label> {
    installer
        .problem_for(topic)
        .map(|problem| wording::issue(&problem.issue))
}

pub(super) fn problem_count(installer: &Installer) -> impl View {
    let count = installer.problems().len();
    collapsible((count > 0).then(|| {
        row! {
            icon(MaterialSymbol::ERROR).color(palette().danger);
            text(tr!("installer.problems", count = count))
                .caption()
                .color(palette().danger);
        }
        .gap(Space::TIGHT)
        .align_items(Align::Center)
    }))
}

pub(super) fn text_input(document: &TextDocument) -> TextField {
    text_field(document)
        .on_change(Installer::typed)
        .width(Length::px(FIELD_WIDTH))
}

pub(super) fn secret_input(installer: &Installer, document: &TextDocument) -> TextField {
    text_input(document).secret(!installer.forms().revealed)
}

pub(super) fn reveal(installer: &Installer) -> impl View {
    let revealed = installer.forms().revealed;
    button(icon(match revealed {
        true => MaterialSymbol::VISIBILITY_OFF,
        false => MaterialSymbol::VISIBILITY,
    }))
    .ghost()
    .icon_only()
    .on_press(Installer::reveal)
    .tooltip(match revealed {
        true => tr!("installer.account.hide"),
        false => tr!("installer.account.show"),
    })
}

pub(super) fn option<M>(
    chosen: bool,
    symbol: MaterialSymbol,
    title: Label,
    detail: Label,
    press: impl IntoHandler<(), (), M>,
) -> impl View {
    tile(chosen, symbol, title, detail).on_press(press)
}

pub(super) fn unavailable_option(symbol: MaterialSymbol, title: Label, detail: Label) -> impl View {
    tile(false, symbol, title, detail).opacity(UNAVAILABLE)
}

const UNAVAILABLE: f32 = 0.5;

fn tile(chosen: bool, symbol: MaterialSymbol, title: Label, detail: Label) -> Container {
    let outline = match chosen {
        true => palette().accent,
        false => palette().outline,
    };
    container(
        row! {
            icon(symbol)
                .extent(Length::px(24.0))
                .color(match chosen {
                    true => palette().accent,
                    false => palette().text_muted,
                });
            column! {
                text(title).label().medium();
                text(detail).caption().muted();
            }
            .gap(Space::TIGHT)
            .grow(1.0);
            icon(match chosen {
                true => MaterialSymbol::RADIO_BUTTON_CHECKED,
                false => MaterialSymbol::RADIO_BUTTON_UNCHECKED,
            })
            .color(match chosen {
                true => palette().accent,
                false => palette().outline,
            });
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Space::NORMAL)
    .radius(Corner::Control)
    .border(1.0, outline)
    .fill_width()
}

pub(super) fn toggle<M>(
    title: Label,
    detail: Option<Label>,
    on: bool,
    toggled: impl IntoHandler<(bool,), (), M>,
) -> impl View {
    row! {
        column! {
            text(title).label();
            detail.map(|detail| text(detail).caption().muted());
        }
        .gap(Space::TIGHT)
        .grow(1.0);
        switch(on).on_toggle(toggled);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .fill_width()
}

pub(super) fn notice(symbol: MaterialSymbol, tint: Color, message: Label) -> impl View {
    banner(message).symbol(symbol).tint(tint)
}
