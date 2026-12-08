use installer_core::{Offer, Topic};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::fields;

pub(super) fn page(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let catalog = &answers.catalog;
    let required: Vec<&str> = catalog
        .components()
        .iter()
        .filter(|component| component.offer == Offer::Required)
        .map(|component| component.name.as_str())
        .collect();
    let offered = catalog.optional().map(|component| {
        let id = component.id.clone();
        let chosen = answers.apps.contains(&component.id);
        row! {
            column! {
                text(component.name.as_str()).label().medium();
                text(component.summary.as_str()).caption().muted();
            }
            .gap(Space::TIGHT)
            .grow(1.0);
            switch(chosen).on_toggle(move |installer: &mut Installer, on: bool| {
                installer.choose_app(id.clone(), on);
            });
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .padding(Space::SNUG)
        .fill_width()
        .build()
        .keyed(("installer-app", component.id.as_str()))
    });
    scrollable(
        column! {
            collapsible(fields::problem(installer, Topic::Catalog).map(|problem| {
                fields::notice(MaterialSymbol::ERROR, palette().danger, problem)
            }))
            .fill_width();
            (!required.is_empty()).then(|| {
                fields::notice(
                    MaterialSymbol::VERIFIED,
                    palette().accent,
                    tr!("installer.apps.required", apps = &required.join(", ")),
                )
            });
            column_of(offered).gap(Space::TIGHT).fill_width();
            text(tr!("installer.apps.later")).caption().muted();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .fill()
}
