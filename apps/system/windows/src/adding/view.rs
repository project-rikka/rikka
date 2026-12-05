use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use windows_library::Kind;
use windows_pe::InstallerKind;

use super::{Adding, Choice, Destination, Inspection, KINDS, MODES, Mode, Picture, Stage, Step};
use crate::library::target_label;
use crate::load::loading;
use crate::manager::Manager;
use crate::progress::bar;
use crate::protonfixes::{self, Site};
use crate::widgets::{failure, icon_button, labelled, note, placeholder};

const PREVIEW: f32 = 64.0;
const CANDIDATE_ICON: f32 = 36.0;
const CONTENT: f32 = 760.0;
const PICKER: f32 = 260.0;

fn installer_label(kind: InstallerKind) -> Label {
    match kind {
        InstallerKind::Unknown => tr!("windows.add.kind-program"),
        InstallerKind::Nsis => tr!("windows.add.kind-installer", kind = "NSIS"),
        InstallerKind::InnoSetup => tr!("windows.add.kind-installer", kind = "Inno Setup"),
        InstallerKind::InstallShield => tr!("windows.add.kind-installer", kind = "InstallShield"),
        InstallerKind::WixBurn => tr!("windows.add.kind-installer", kind = "WiX Burn"),
        InstallerKind::Msi => tr!("windows.add.kind-installer", kind = "Windows Installer"),
        InstallerKind::MsiWrapper => tr!("windows.add.kind-installer", kind = "MSI wrapper"),
        InstallerKind::SevenZipSfx => tr!("windows.add.kind-installer", kind = "7-Zip SFX"),
        InstallerKind::ZipSfx => tr!("windows.add.kind-installer", kind = "ZIP SFX"),
        InstallerKind::CabSfx => tr!("windows.add.kind-installer", kind = "IExpress"),
    }
}

fn step_label(step: Step) -> Label {
    match step {
        Step::CreatingPrefix => tr!("windows.add.step-creating"),
        Step::Preparing => tr!("windows.add.step-preparing"),
        Step::Installing => tr!("windows.add.step-installing"),
        Step::Detecting => tr!("windows.add.step-detecting"),
        Step::Saving => tr!("windows.add.step-saving"),
    }
}

fn preview(icon: Option<&Picture>, kind: Kind, side: f32) -> Element {
    match icon {
        Some(picture) => container(image(picture.source()).fit(ImageFit::Contain).fill())
            .padding(Inset::all(side * 0.08))
            .background(palette().surface_variant)
            .radius(14.0)
            .size(Length::px(side), Length::px(side))
            .any(),
        None => placeholder(crate::widgets::kind_symbol(kind), side, 14.0),
    }
}

fn destination_editor(manager: &Manager, adding: &Adding, inspection: &Inspection) -> Element {
    let fixed = inspection
        .inside
        .as_ref()
        .map(|(prefix, _)| prefix)
        .or(inspection.shortcut.as_ref().map(|(prefix, _)| prefix));
    if let Some(prefix) = fixed {
        return note(
            MaterialSymbol::FOLDER_MANAGED,
            palette().text_muted,
            tr!(
                "windows.add.inside",
                prefix = manager.prefix_name(prefix).as_str()
            ),
        );
    }
    let entries = manager.prefix_entries();
    let existing = match &adding.destination {
        Destination::NewPrefix => None,
        Destination::Existing(id) => Some(id.clone()),
    };
    let picker = existing.as_ref().map(|id| {
        container(
            combo(entries.iter().position(|entry| entry.prefix.id() == id))
                .options(
                    entries
                        .iter()
                        .map(|entry| Label::from(entry.metadata.name.clone())),
                )
                .on_select(Manager::set_destination_existing)
                .width(Length::px(PICKER)),
        )
        .align_x(Align::End)
        .fill_width()
    });
    column! {
        field(
            tr!("windows.add.prefix"),
            segmented(usize::from(existing.is_some()))
                .segments([tr!("windows.add.prefix-new"), tr!("windows.add.prefix-existing")])
                .enabled(!entries.is_empty() || existing.is_some())
                .on_select(Manager::set_destination_new)
                .width(Length::px(PICKER)),
        );
        collapsible(picker).lead(Space::SNUG).fill_width();
    }
    .fill_width()
    .any()
}

fn editing(manager: &Manager, adding: &Adding, inspection: &Inspection) -> Element {
    let installer = inspection.installer != InstallerKind::Unknown;
    let silent = (adding.mode == Mode::Install)
        .then(|| inspection.installer.silent_install())
        .flatten()
        .map(|_| {
            field(
                tr!("windows.add.silent"),
                switch(adding.silent).on_toggle(Manager::set_silent),
            )
        });
    let mode =
        (installer && inspection.shortcut.is_none() && inspection.inside.is_none()).then(|| {
            field(
                tr!("windows.add.mode"),
                segmented(
                    MODES
                        .iter()
                        .position(|mode| *mode == adding.mode)
                        .unwrap_or_default(),
                )
                .segments([tr!("windows.add.mode-install"), tr!("windows.add.mode-add")])
                .on_select(Manager::set_adding_mode)
                .width(Length::px(PICKER)),
            )
        });
    let action = match adding.mode {
        Mode::Install => tr!("windows.add.install"),
        Mode::Add => tr!("windows.add.add"),
    };
    column! {
        section(
            tr!("windows.add.program"),
            column! {
                row! {
                    preview(inspection.icon.as_ref(), adding.kind, PREVIEW);
                    column! {
                        text_field(&adding.name)
                            .placeholder(tr!("windows.add.name"))
                            .on_change(|| {})
                            .fill_width();
                        text(installer_label(inspection.installer)).caption().muted();
                    }
                    .gap(Space::SNUG)
                    .grow(1.0)
                    .min_width(0.0);
                }
                .gap(Space::NORMAL)
                .align_items(Align::Center)
                .fill_width();
                field(
                    tr!("windows.add.kind"),
                    segmented(KINDS.iter().position(|kind| *kind == adding.kind).unwrap_or_default())
                        .segments([tr!("windows.kind.game"), tr!("windows.kind.application")])
                        .on_select(Manager::set_adding_kind)
                        .width(Length::px(PICKER)),
                );
                mode;
                collapsible(silent).fill_width();
                destination_editor(manager, adding, inspection);
            }
            .gap(Space::NORMAL)
            .fill_width(),
        );
        section(
            tr!("windows.settings.protonfixes"),
            protonfixes::picker(
                Site::Adding,
                &adding.protonfixes,
                adding.protonfixes_id.as_deref(),
                manager.umu_failure(),
                true,
            ),
        );
        row! {
            spacer().grow(1.0);
            button(text(tr!("windows.action.cancel"))).ghost().on_press(Manager::cancel_adding);
            button(labelled(match adding.mode {
                Mode::Install => MaterialSymbol::INSTALL_DESKTOP,
                Mode::Add => MaterialSymbol::ADD,
            }, action))
            .primary()
            .on_press(Manager::start_adding);
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .any()
}

fn working(step: Step) -> Element {
    container(
        column! {
            motion::roll(step, text(step_label(step)).label());
            bar(None);
            match step {
                Step::Installing => motion::swap("hint", text(tr!("windows.add.installing-hint")).caption().muted().fill_width()),
                _ => motion::swap("no-hint", spacer()),
            };
            row! {
                spacer().grow(1.0);
                button(text(tr!("windows.action.cancel")))
                    .ghost()
                    .enabled(step == Step::Installing)
                    .on_press(Manager::cancel_adding);
            }
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .surface()
    .radius(Corner::Panel)
    .padding(Space::LOOSE)
    .fill_width()
    .any()
}

fn choosing(choices: &[Choice], exit: Option<i32>, kind: Kind) -> Element {
    let chosen = choices.iter().filter(|choice| choice.chosen).count();
    let rows: Vec<Element> = choices
        .iter()
        .enumerate()
        .map(|(at, choice)| {
            row! {
                checkbox(choice.chosen).on_toggle(move |manager: &mut Manager, on: bool| manager.toggle_choice(at, on));
                preview(choice.icon.as_ref(), kind, CANDIDATE_ICON);
                column! {
                    text(choice.candidate.name.clone()).label().no_wrap();
                    text(target_label(&choice.candidate.target)).caption().muted().no_wrap();
                }
                .gap(Space::HAIR)
                .grow(1.0)
                .min_width(0.0);
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width()
            .build()
            .keyed(hash_of(&choice.candidate.shortcut))
        })
        .collect();
    let exit_note = exit.map(|code| {
        note(
            MaterialSymbol::INFO,
            palette().warning,
            tr!("windows.add.installer-exit", code = &code.to_string()),
        )
    });
    let body = match choices.is_empty() {
        true => motion::swap(
            "none",
            status_page(MaterialSymbol::SEARCH_OFF, tr!("windows.add.none-found"))
                .compact()
                .action(
                    button(labelled(MaterialSymbol::FOLDER_OPEN, tr!("windows.add.choose-manually")))
                        .secondary()
                        .on_press(Manager::choose_installed_program),
                )
                .fill_width(),
        ),
        false => motion::swap(
            "found",
            column! {
                text(tr!("windows.add.found")).caption().muted();
                column_of(rows).gap(Space::SNUG).fill_width();
                row! {
                    button(labelled(MaterialSymbol::FOLDER_OPEN, tr!("windows.add.choose-manually")))
                        .ghost()
                        .on_press(Manager::choose_installed_program);
                    spacer().grow(1.0);
                    button(labelled(MaterialSymbol::ADD, tr!("windows.add.add-chosen", count = &chosen.to_string())))
                        .primary()
                        .enabled(chosen > 0)
                        .on_press(Manager::add_chosen);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width();
            }
            .gap(Space::NORMAL)
            .fill_width(),
        ),
    };
    section(
        tr!("windows.add.installed"),
        column! {
            exit_note;
            body;
        }
        .gap(Space::NORMAL)
        .fill_width(),
    )
    .any()
}

pub(crate) fn view(manager: &Manager) -> Element {
    let Some(adding) = &manager.adding else {
        return status_page(MaterialSymbol::ADD, tr!("windows.add.nothing"))
            .fill()
            .any();
    };
    let header = row! {
        icon_button(MaterialSymbol::ARROW_BACK, tr!("windows.action.back"), Manager::cancel_adding);
        column! {
            text(tr!("windows.add.title")).title().bold();
            text(adding.path.display().to_string()).caption().muted().no_wrap();
        }
        .gap(Space::HAIR)
        .grow(1.0)
        .min_width(0.0);
    }
    .gap(Space::NORMAL)
    .align_items(Align::Center)
    .padding(Inset::edges(
        Space::WIDE,
        Space::WIDE,
        Space::NORMAL,
        Space::WIDE,
    ))
    .fill_width();
    let body = loading(&adding.inspection, |inspection| {
        let stage = match &adding.stage {
            Stage::Editing => motion::swap("editing", editing(manager, adding, inspection)),
            Stage::Working { step, .. } => motion::swap("working", working(*step)),
            Stage::Choosing { choices, exit, .. } => {
                motion::swap("choosing", choosing(choices, *exit, adding.kind))
            }
        };
        column! {
            failure("adding", adding.error.as_deref());
            stage;
        }
        .gap(Space::NORMAL)
        .fill_width()
    });
    column! {
        header;
        scrollable(
            container(body)
                .padding(Inset::edges(Space::NONE, Space::WIDE, Space::WIDE, Space::WIDE))
                .max_width(CONTENT)
                .fill_width(),
        )
        .grow(1.0)
        .fill_width();
    }
    .fill()
    .any()
}
