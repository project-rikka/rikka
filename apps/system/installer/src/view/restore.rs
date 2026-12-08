use installer_core::{Start, Topic};
use installer_sys::{DEMO_PASSPHRASE, Mode};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::restoring::Search;
use crate::view::fields;

pub(super) fn page(installer: &Installer) -> impl View {
    let body = match installer.answers().start {
        Start::Backup => motion::swap("backup", backup(installer).fill()),
        Start::Repository | Start::Fresh => {
            motion::swap("repository", repository(installer).fill())
        }
    };
    column! {
        container(body).grow(1.0).fill_width();
        restored(installer);
    }
    .gap(Space::ROOMY)
    .fill()
}

fn backup(installer: &Installer) -> rikka_widgets::Flex {
    let forms = installer.forms();
    let restoring = installer.restoring();
    let path = forms.backup_path.text();
    let listing = match &restoring.search {
        Search::Idle | Search::Searching => motion::swap(
            "searching",
            row! {
                spinner().extent(Length::px(18.0));
                text(tr!("installer.restore.searching")).muted();
            }
            .gap(Space::SNUG)
            .align_items(Align::Center),
        ),
        Search::Found(found) if found.is_empty() => motion::swap(
            "none",
            row! {
                text(tr!("installer.restore.none-found")).muted().grow(1.0);
                button(tr!("installer.restore.search-again"))
                    .secondary()
                    .small()
                    .on_press(Installer::search_backups);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width(),
        ),
        Search::Found(found) => {
            let selected = found.iter().position(|backup| backup.path == path);
            motion::swap(
                "found",
                list(found.iter().map(|backup| {
                    let name = backup
                        .path
                        .rsplit('/')
                        .next()
                        .unwrap_or(&backup.path)
                        .to_owned();
                    list_item(name)
                        .secondary(tr!("installer.restore.on-drive", drive = &backup.drive))
                        .icon(MaterialSymbol::DRAFT)
                }))
                .selected(selected)
                .on_select(Installer::choose_backup)
                .fill(),
            )
        }
    };
    column! {
        fields::labeled(tr!("installer.restore.found"), container(listing).grow(1.0).fill_width(), None)
            .grow(1.0)
            .fill_width();
        fields::labeled(
            tr!("installer.restore.path"),
            text_field(&forms.backup_path)
                .placeholder("/run/rikka-installer/drives/…/laptop.rikka-backup")
                .on_change(Installer::restore_typed)
                .fill_width(),
            fields::problem(installer, Topic::BackupPath),
        )
        .fill_width();
        fields::labeled(
            tr!("installer.restore.passphrase"),
            row! {
                fields::secret_input(installer, &forms.backup_passphrase)
                    .on_change(Installer::restore_typed)
                    .on_submit(Installer::next);
                fields::reveal(installer);
            }
            .gap(Space::TIGHT)
            .align_items(Align::Center),
            fields::problem(installer, Topic::BackupPassphrase),
        )
        .fill_width();
        (installer.mode() == Mode::Demo).then(|| {
            fields::notice(
                MaterialSymbol::INFO,
                palette().accent,
                tr!("installer.restore.demo-passphrase", passphrase = DEMO_PASSPHRASE),
            )
        });
    }
    .gap(Space::NORMAL)
}

fn repository(installer: &Installer) -> rikka_widgets::Flex {
    column! {
        fields::labeled(
            tr!("installer.restore.repository"),
            text_field(&installer.forms().repository)
                .placeholder("https://example.com/me/rikka.git")
                .on_change(Installer::restore_typed)
                .on_submit(Installer::next)
                .fill_width(),
            fields::problem(installer, Topic::Repository),
        )
        .fill_width();
        text(tr!("installer.restore.repository-detail")).caption().muted();
    }
    .gap(Space::ROOMY)
}

fn restored(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let content = match (
        &answers.restored,
        fields::problem(installer, Topic::Restore),
    ) {
        (_, Some(problem)) => {
            Some(fields::notice(MaterialSymbol::ERROR, palette().danger, problem).any())
        }
        (Some(restored), None) => Some(
            fields::notice(
                MaterialSymbol::CHECK_CIRCLE,
                palette().success,
                tr!("installer.restore.read", modules = restored.modules.len()),
            )
            .any(),
        ),
        (None, None) => None,
    };
    collapsible(content).fill_width()
}
