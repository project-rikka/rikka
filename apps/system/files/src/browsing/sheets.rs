use std::hash::Hash;

use files_core::Location;
use files_vfs::{Conflict, Denial, Question};
use rikka_app::prelude::*;
use rikka_file_operations::Resolution;
use rikka_format::format_bytes;
use rikka_ui::{Element, View};
use rikka_widgets::column;

use crate::browsing::{Browsing, Commands, Elevation, Jobs};
use crate::services::Services;
use crate::tab::Tab;
use crate::{frame, listing, wording};

const QUESTION_KEY: &str = "files-question";
const QUESTION_WIDTH: f32 = 520.0;

#[derive(Clone, Debug)]
pub(crate) enum Sheet {
    Properties {
        heading: String,
        lines: Vec<(String, String)>,
    },
    ConfirmDelete {
        items: Vec<Location>,
        admin: bool,
    },
    Elevate(Elevation),
}

pub(crate) fn properties(services: &Services, tab: &Tab) -> Option<Sheet> {
    let chosen = tab.selected_entries();
    if chosen.is_empty() {
        return None;
    }
    if chosen.len() > 1 {
        let bytes: u64 = chosen.iter().map(|entry| entry.size).sum();
        let folders = chosen.iter().filter(|entry| entry.is_directory()).count();
        return Some(Sheet::Properties {
            heading: tr!("files.properties.items", count = chosen.len()).to_string(),
            lines: vec![
                (
                    tr!("files.properties.folders").to_string(),
                    folders.to_string(),
                ),
                (
                    tr!("files.properties.files").to_string(),
                    (chosen.len() - folders).to_string(),
                ),
                (
                    tr!("files.properties.total-size").to_string(),
                    wording::size_detailed(bytes),
                ),
            ],
        });
    }

    let entry = chosen[0];
    services
        .mime
        .set_language(&rikka_i18n::current_locale().to_string());
    let mut lines = vec![
        (
            tr!("files.properties.kind").to_string(),
            tr!(
                "files.properties.kind-detail",
                description = &listing::describe(services, entry),
                mime = &entry.mime.to_string(),
            )
            .to_string(),
        ),
        (
            tr!("files.properties.location").to_string(),
            entry
                .location
                .parent()
                .map_or_else(String::new, |at| at.display()),
        ),
    ];
    if !entry.is_directory() {
        lines.push((
            tr!("files.properties.size").to_string(),
            wording::size_detailed(entry.size),
        ));
    }
    lines.push((
        tr!("files.properties.modified").to_string(),
        files_core::format::timestamp(entry.modified),
    ));
    if entry.created.is_some() {
        lines.push((
            tr!("files.properties.created").to_string(),
            files_core::format::timestamp(entry.created),
        ));
    }
    lines.push((
        tr!("files.properties.permissions").to_string(),
        files_core::format::permissions(entry.mode),
    ));
    if let Some(link) = &entry.link {
        lines.push((
            tr!("files.properties.target").to_string(),
            link.target.to_string_lossy().into_owned(),
        ));
    }
    Some(Sheet::Properties {
        heading: entry.name.clone(),
        lines,
    })
}

pub(crate) fn layers<B: Browsing>(sheet: &Sheet, key: impl Hash + 'static) -> Vec<Element> {
    frame::sheet(
        frame::SHEET_WIDTH,
        key,
        column! {
            body(sheet);
            buttons::<B>(sheet);
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        B::close_sheet,
    )
}

fn body(sheet: &Sheet) -> Element {
    match sheet {
        Sheet::Properties { heading, lines } => column! {
            text(heading.as_str()).semibold();
            for (name, value) in lines {
                row! {
                    text(name.as_str()).caption().muted().width(120.0);
                    text(value.as_str()).caption().grow(1.0);
                }
                .gap(Space::NORMAL);
            }
        }
        .gap(Space::SNUG)
        .build(),
        Sheet::ConfirmDelete { items, admin } => column! {
            text(match admin {
                true => tr!("files.admin.confirm-delete"),
                false => tr!("files.dialog.confirm-delete"),
            })
            .semibold();
            text(match admin {
                true => tr!("files.admin.confirm-delete-detail", count = items.len()),
                false => tr!("files.dialog.confirm-delete-detail", count = items.len()),
            })
            .caption();
        }
        .gap(Space::NORMAL)
        .build(),
        Sheet::Elevate(elevation) => column! {
            text(tr!("files.admin.heading")).semibold();
            text(match elevation {
                Elevation::Create { at, folder: true } => {
                    tr!("files.admin.create-folder", name = &at.name())
                }
                Elevation::Create { at, folder: false } => {
                    tr!("files.admin.create-file", name = &at.name())
                }
                Elevation::Rename { at, name } => {
                    tr!("files.admin.rename", name = &at.name(), to = name.as_str())
                }
            })
            .caption();
        }
        .gap(Space::NORMAL)
        .build(),
    }
}

fn buttons<B: Browsing>(sheet: &Sheet) -> Element {
    let confirm = match sheet {
        Sheet::Properties { .. } => {
            return row! {
                spacer().grow(1.0);
                button(text(tr!("files.dialog.close")))
                    .primary()
                    .on_press(B::close_sheet);
            }
            .gap(Space::SNUG)
            .build();
        }
        Sheet::ConfirmDelete { .. } => button(text(tr!("files.dialog.delete"))).danger(),
        Sheet::Elevate(_) => button(text(tr!("files.admin.continue"))).primary(),
    };
    row! {
        spacer().grow(1.0);
        button(text(tr!("files.dialog.cancel")))
            .ghost()
            .on_press(B::close_sheet);
        confirm.on_press(B::confirm_sheet);
    }
    .gap(Space::SNUG)
    .build()
}

pub(crate) fn question(question: &Question) -> Vec<Element> {
    match question {
        Question::Conflict(conflict) => collision(conflict),
        Question::Denied(denial) => refusal(denial),
    }
}

fn refusal(denial: &Denial) -> Vec<Element> {
    let name = denial.at.name();
    let (heading, detail, proceed) = match denial.permanent {
        true => (
            tr!("files.admin.untrashable", name = &name),
            tr!("files.admin.untrashable-detail"),
            button(text(tr!("files.admin.erase"))).danger(),
        ),
        false => (
            tr!("files.admin.denied", name = &name),
            tr!("files.admin.denied-detail"),
            button(text(tr!("files.admin.continue"))).primary(),
        ),
    };
    frame::sheet(
        QUESTION_WIDTH,
        (QUESTION_KEY, "denied"),
        column! {
            text(heading).semibold();
            text(detail).caption().muted();
            row! {
                button(text(tr!("files.conflict.skip-all")))
                    .ghost()
                    .small()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, true));
                spacer().grow(1.0);
                button(text(tr!("files.conflict.skip")))
                    .ghost()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, false));
                proceed.on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Elevate, true));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        |jobs: &mut Jobs| jobs.cancel(),
    )
}

fn collision(question: &Conflict) -> Vec<Element> {
    let describe = |entry: &files_core::Entry| {
        tr!(
            "files.conflict.detail",
            size = &format_bytes(entry.size),
            modified = &files_core::format::timestamp(entry.modified),
        )
    };
    frame::sheet(
        QUESTION_WIDTH,
        (QUESTION_KEY, "conflict"),
        column! {
            text(tr!("files.conflict.exists", name = &question.source.name)).semibold();
            column! {
                row! {
                    text(tr!("files.conflict.source")).caption().muted().width(110.0);
                    text(describe(&question.source)).caption();
                }
                .gap(Space::SNUG);
                row! {
                    text(tr!("files.conflict.existing")).caption().muted().width(110.0);
                    text(describe(&question.existing)).caption();
                }
                .gap(Space::SNUG);
            }
            .gap(Space::TIGHT);
            row! {
                button(text(tr!("files.conflict.skip-all")))
                    .ghost()
                    .small()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, true));
                spacer().grow(1.0);
                button(text(tr!("files.conflict.skip")))
                    .ghost()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Skip, false));
                button(text(tr!("files.conflict.keep")))
                    .secondary()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Keep, false));
                button(text(tr!("files.conflict.replace")))
                    .primary()
                    .on_press(|jobs: &mut Jobs| jobs.resolve(Resolution::Replace, false));
            }
            .gap(Space::SNUG)
            .align_items(Align::Center);
        }
        .gap(Space::ROOMY)
        .padding(20.0),
        |jobs: &mut Jobs| jobs.cancel(),
    )
}
