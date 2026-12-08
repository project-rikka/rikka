use installer_core::{LOCALES, Start};
use rikka_app::prelude::*;
use rikka_widgets::column;

use crate::installer::Installer;
use crate::view::fields;
use crate::wording;

pub(super) fn page(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let selected = LOCALES.iter().position(|locale| locale == answers.locale);
    let languages = list(LOCALES.iter().map(|locale| {
        list_item(wording::language_name(&locale.language_tag(), locale.label))
            .secondary(locale.label)
    }))
    .selected(selected)
    .reveals(selected)
    .on_select(Installer::choose_locale)
    .grow(1.0)
    .fill_width();

    let starts = Start::ALL.iter().map(|start| {
        let (title, detail) = wording::start(*start);
        let chosen = *start;
        fields::option(
            answers.start == chosen,
            match chosen {
                Start::Fresh => MaterialSymbol::INSTALL_DESKTOP,
                Start::Backup => MaterialSymbol::SETTINGS_BACKUP_RESTORE,
                Start::Repository => MaterialSymbol::CLOUD_DOWNLOAD,
            },
            title,
            detail,
            move |installer: &mut Installer| installer.choose_start(chosen),
        )
    });

    column! {
        fields::labeled(tr!("installer.welcome.language"), languages, None)
            .grow(1.0)
            .fill_width();
        fields::labeled(
            tr!("installer.welcome.start"),
            column_of(starts).gap(Space::SNUG).fill_width(),
            None,
        )
        .fill_width();
    }
    .gap(Space::ROOMY)
    .fill()
}
