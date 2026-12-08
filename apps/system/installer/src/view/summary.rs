use installer_core::{Change, Method, Step};
use rikka_app::prelude::*;
use rikka_widgets::{column, row};

use crate::installer::Installer;
use crate::view::{STAGE, fields};
use crate::wording;

const CONFIRM_WIDTH: f32 = 520.0;

pub(super) fn page(installer: &Installer) -> impl View {
    let answers = installer.answers();
    let problems = installer.all_problems();
    let locale = answers.locale;
    let region = vec![
        wording::language_name(&locale.language_tag(), locale.label),
        answers.keyboard.label.to_owned(),
        wording::zone(&answers.timezone),
    ];
    let storage = &answers.storage;
    let mut disk = vec![wording::method(storage.method).to_string()];
    if storage.method != Method::Manual
        && let Some(target) = storage.target()
    {
        disk.push(format!(
            "{} · {} · {}",
            wording::disk_name(target),
            target.path,
            wording::size(target.size)
        ));
        disk.push(storage.filesystem.label().to_owned());
    }
    if storage.encrypts() {
        disk.push(tr!("installer.summary.encrypted").to_string());
    }
    let changes = storage
        .layout()
        .map(|layout| layout.changes())
        .unwrap_or_default();
    let mut account = vec![format!("{}@{}", answers.username, answers.hostname)];
    if !answers.full_name.trim().is_empty() {
        account.insert(0, answers.full_name.clone());
    }
    if answers.set_root_password {
        account.push(tr!("installer.summary.root-password").to_string());
    }
    let apps: Vec<String> = answers
        .catalog
        .optional()
        .filter(|component| answers.apps.contains(&component.id))
        .map(|component| component.name.clone())
        .collect();
    let mut system = Vec::new();
    if let Some(driver) = answers.nvidia_driver() {
        system.push(match driver.open() {
            true => tr!("installer.system.nvidia-open").to_string(),
            false => tr!("installer.system.nvidia-legacy").to_string(),
        });
    }
    if answers.allow_unfree {
        system.push(tr!("installer.system.unfree").to_string());
    }
    if answers.openssh {
        system.push(tr!("installer.system.ssh").to_string());
    }
    if answers.sudo_rs {
        system.push(tr!("installer.system.sudo-rs").to_string());
    }
    scrollable(
        column! {
            collapsible((!problems.is_empty()).then(|| {
                column_of(problems.iter().map(|problem| {
                    fields::notice(
                        MaterialSymbol::ERROR,
                        palette().danger,
                        tr!(
                            "installer.summary.problem",
                            step = &wording::step(problem.step).to_string(),
                            issue = &wording::issue(&problem.issue).to_string()
                        ),
                    )
                }))
                .gap(Space::TIGHT)
                .fill_width()
            }))
            .fill_width();
            answers.restored.as_ref().map(|restored| {
                section(
                    Step::Restore,
                    MaterialSymbol::SETTINGS_BACKUP_RESTORE,
                    vec![tr!("installer.restore.read", modules = restored.modules.len()).to_string()],
                )
            });
            section(Step::Region, MaterialSymbol::LANGUAGE, region);
            column! {
                section(Step::Storage, MaterialSymbol::HARD_DRIVE_2, disk);
                changes_list(&changes);
            }
            .gap(Space::SNUG)
            .fill_width();
            section(Step::Account, MaterialSymbol::PERSON, account);
            section(
                Step::Apps,
                MaterialSymbol::APPS,
                match apps.is_empty() {
                    true => vec![tr!("installer.summary.no-apps").to_string()],
                    false => vec![apps.join(", ")],
                },
            );
            section(
                Step::System,
                MaterialSymbol::TUNE,
                match system.is_empty() {
                    true => vec![tr!("installer.summary.defaults").to_string()],
                    false => system,
                },
            );
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .fill()
}

fn section(step: Step, symbol: MaterialSymbol, lines: Vec<String>) -> impl View {
    container(
        row! {
            icon(symbol).color(palette().accent);
            column! {
                text(wording::step(step)).label().medium();
                column_of(lines.into_iter().map(|line| text(line).caption().muted()))
                    .gap(Space::NONE)
                    .fill_width();
            }
            .gap(Space::TIGHT)
            .grow(1.0);
            button(tr!("installer.summary.change"))
                .ghost()
                .small()
                .on_press(move |installer: &mut Installer| installer.revisit(step));
        }
        .gap(Space::NORMAL)
        .align_items(Align::Start)
        .fill_width(),
    )
    .padding(Space::NORMAL)
    .radius(Corner::Control)
    .border(1.0, palette().outline)
    .fill_width()
}

fn changes_list(changes: &[Change]) -> impl View {
    column_of(changes.iter().map(|change| {
        let destroys = change.destroys();
        row! {
            icon(match destroys {
                true => MaterialSymbol::WARNING,
                false => MaterialSymbol::CHECK,
            })
            .extent(Length::px(16.0))
            .color(match destroys {
                true => palette().danger,
                false => palette().text_muted,
            });
            text(wording::change(change))
                .caption()
                .color(match destroys {
                    true => palette().danger,
                    false => palette().text_muted,
                })
                .grow(1.0);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width()
    }))
    .gap(Space::TIGHT)
    .padding(Space::SNUG)
    .fill_width()
}

pub(super) fn confirmation(installer: &Installer) -> Vec<Element> {
    let destroyed: Vec<Change> = installer
        .answers()
        .storage
        .layout()
        .map(|layout| {
            layout
                .changes()
                .into_iter()
                .filter(Change::destroys)
                .collect()
        })
        .unwrap_or_default();
    let erases = !destroyed.is_empty();
    let body = column! {
        match erases {
            true => text(tr!("installer.confirm.erases")).any(),
            false => text(tr!("installer.confirm.keeps")).any(),
        };
        changes_list(&destroyed);
        text(tr!("installer.confirm.power")).caption().muted();
        (!installer.mode().is_live()).then(|| {
            fields::notice(MaterialSymbol::INFO, palette().accent, tr!("installer.confirm.pretend"))
        });
    }
    .gap(Space::NORMAL)
    .fill_width();
    let accept = match erases {
        true => tr!("installer.confirm.erase-and-install"),
        false => tr!("installer.action.install"),
    };
    dialog(tr!("installer.confirm.title"), body)
        .cancel(tr!("installer.action.cancel"), Installer::cancel_install)
        .accept(accept, Installer::begin_install)
        .width(CONFIRM_WIDTH)
        .keyed("installer-confirm")
        .centered_on(STAGE)
        .with_scrim()
}
