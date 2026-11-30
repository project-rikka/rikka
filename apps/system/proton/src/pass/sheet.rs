use std::sync::Arc;

use proton_session::{ErrorBanner, Failure};
use proton_vaults::{Entry, FolderLimit, Location, MoveBlock, Vaults};
use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};

use crate::pane;
use crate::pass::{Pass, marks};

pub(crate) const STAGE: &str = "proton-pass-stage";

const WIDTH: f32 = 400.0;
const PICKER: f32 = 320.0;
const TARGET: f32 = 36.0;
const INDENT: f32 = 16.0;
const MARK: f32 = 24.0;

#[derive(Debug)]
pub(crate) enum Task {
    Create(Location),
    Rename(Location),
    Delete(Location),
    Relocate(Location),
    Move(Moving),
}

#[derive(Debug, Clone)]
pub(crate) struct Moving {
    pub(crate) entries: Vec<Entry>,
    pub(crate) from: Option<Location>,
}

#[derive(Debug, State)]
pub(crate) struct FolderSheet {
    task: Task,
    name: TextDocument,
    busy: bool,
    error: ErrorBanner,
}

impl FolderSheet {
    pub(crate) fn new(task: Task, name: &str) -> FolderSheet {
        FolderSheet {
            task,
            name: TextDocument::new(name),
            busy: false,
            error: ErrorBanner::default(),
        }
    }

    pub(crate) fn task(&self) -> &Task {
        &self.task
    }

    pub(crate) fn named(&self) -> String {
        self.name.text().trim().to_owned()
    }

    pub(crate) fn working(&mut self) {
        self.busy = true;
        self.error.clear();
    }

    pub(crate) fn failed(&mut self, failure: Failure) {
        self.busy = false;
        self.error.set(failure);
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) at: Location,
    depth: usize,
    name: String,
    mark: (MaterialSymbol, Color),
    blocked: Option<Label>,
}

pub(crate) fn view(vault: &Pass, sheet: &FolderSheet) -> Element {
    let (key, content) = match &sheet.task {
        Task::Create(parent) => (
            "proton-pass-folder-create",
            naming(
                sheet,
                match parent.is_vault() {
                    true => tr!("proton.pass.new-folder"),
                    false => tr!("proton.pass.new-subfolder"),
                },
                Some(place(vault.vaults(), parent)),
                tr!("proton.pass.folder-create"),
            ),
        ),
        Task::Rename(_) => (
            "proton-pass-folder-rename",
            naming(
                sheet,
                tr!("proton.pass.folder-rename"),
                None,
                tr!("proton.pass.save"),
            ),
        ),
        Task::Delete(at) => ("proton-pass-folder-delete", deleting(vault, sheet, at)),
        Task::Relocate(at) => (
            "proton-pass-folder-relocate",
            picking(
                vault,
                sheet,
                tr!(
                    "proton.pass.move-named",
                    name = folder_name(vault.vaults(), at).as_str()
                ),
                None,
            ),
        ),
        Task::Move(moving) => (
            "proton-pass-items-move",
            picking(
                vault,
                sheet,
                moving_title(vault.vaults(), moving),
                moving
                    .from
                    .as_ref()
                    .filter(|from| {
                        vault
                            .vaults()
                            .folders(&from.share)
                            .is_some_and(|tree| tree.has_children(from.folder.as_ref()))
                    })
                    .map(|_| tr!("proton.pass.move-skips-subfolders")),
            ),
        ),
    };

    sheet_frame(content, key, sheet.busy)
}

fn sheet_frame(content: impl View, key: &'static str, busy: bool) -> Element {
    sheet(content)
        .width(WIDTH)
        .keyed(key)
        .centered_on(STAGE)
        .on_dismiss(move |vault: &mut Pass| {
            if busy {
                skip_view();
                return;
            }
            vault.close_sheet();
        })
        .build()
}

fn naming(sheet: &FolderSheet, heading: Label, inside: Option<String>, go: Label) -> Element {
    column! {
        text(heading).label().semibold();
        if let Some(inside) = inside {
            text(tr!("proton.pass.folder-inside", place = inside.as_str()))
                .caption()
                .muted()
                .no_wrap();
        }
        text_field(&sheet.name)
            .placeholder(tr!("proton.pass.folder-name"))
            .autofocus(true)
            .on_submit(|vault: &mut Pass| vault.keep_folder())
            .fill_width();
        pane::error_banner(&sheet.error, |sheet: &mut FolderSheet| &mut sheet.error);
        row! {
            spacer().grow(1.0);
            button(text(tr!("proton.pass.cancel")))
                .ghost()
                .enabled(!sheet.busy)
                .on_press(|vault: &mut Pass| vault.close_sheet());
            button(text(go))
                .primary()
                .loading(sheet.busy)
                .on_press(|vault: &mut Pass| vault.keep_folder());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .padding(20.0)
    .fill_width()
    .build()
}

fn deleting(vault: &Pass, sheet: &FolderSheet, at: &Location) -> Element {
    let name = folder_name(vault.vaults(), at);

    column! {
        text(tr!("proton.pass.folder-delete-title", name = name.as_str()))
            .label()
            .semibold();
        text(tr!("proton.pass.folder-delete-body")).muted().fill_width();
        pane::error_banner(&sheet.error, |sheet: &mut FolderSheet| &mut sheet.error);
        row! {
            spacer().grow(1.0);
            button(text(tr!("proton.pass.cancel")))
                .ghost()
                .enabled(!sheet.busy)
                .on_press(|vault: &mut Pass| vault.close_sheet());
            button(text(tr!("proton.pass.delete")))
                .danger()
                .loading(sheet.busy)
                .on_press(|vault: &mut Pass| vault.drop_folder());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width();
    }
    .gap(Space::NORMAL)
    .padding(20.0)
    .fill_width()
    .build()
}

fn picking(vault: &Pass, sheet: &FolderSheet, heading: Label, note: Option<Label>) -> Element {
    let targets = Arc::new(vault.targets());
    let reached = Arc::clone(&targets);
    let named = Arc::clone(&targets);
    let busy = sheet.busy;
    let count = targets.len();

    column! {
        column! {
            text(heading).label().semibold().no_wrap();
            if let Some(note) = note {
                text(note).caption().muted().fill_width();
            }
        }
        .gap(Space::TIGHT)
        .padding(Inset::exact(20.0, 20.0, 0.0, 20.0))
        .fill_width();
        pane::error_banner(&sheet.error, |sheet: &mut FolderSheet| &mut sheet.error);
        lazy_column(count, move |slot| target(&targets[slot.index], busy).height(TARGET).build())
            .uniform(TARGET)
            .gap(Space::HAIR)
            .padding(Inset::xy(8.0, 0.0))
            .lit(true)
            .reachable(move |at| !busy && reached[at].blocked.is_none())
            .named(move |at| hash_of(&named[at].at))
            .on_select(|vault: &mut Pass, at: usize| vault.move_to(at))
            .height((count as f32 * (TARGET + 1.0)).min(PICKER))
            .fill_width();
        row! {
            if busy {
                spinner().extent(Length::px(15.0));
            }
            spacer().grow(1.0);
            button(text(tr!("proton.pass.cancel")))
                .ghost()
                .enabled(!busy)
                .on_press(|vault: &mut Pass| vault.close_sheet());
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .padding(Inset::exact(0.0, 20.0, 20.0, 20.0))
        .fill_width();
    }
    .gap(Space::NORMAL)
    .fill_width()
    .build()
}

fn target(target: &Target, busy: bool) -> Container {
    let (symbol, tint) = target.mark;
    let muted = busy || target.blocked.is_some();

    container(
        row! {
            spacer().width(target.depth as f32 * INDENT);
            marks::badge(symbol, tint, MARK);
            text(target.name.clone())
                .label()
                .color(match muted {
                    true => palette().text_muted,
                    false => palette().text,
                })
                .no_wrap()
                .grow(1.0);
            if let Some(blocked) = target.blocked.clone() {
                text(blocked).caption().muted().no_wrap();
            }
        }
        .gap(Space::SNUG)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(8.0, 0.0))
    .center()
    .fill_width()
}

impl Pass {
    pub(crate) fn targets(&self) -> Vec<Target> {
        let Some(sheet) = self.sheet() else {
            return Vec::new();
        };
        let vaults = self.vaults();
        let access = self.folder_access();
        let mut targets = Vec::new();

        for vault in vaults.vaults().iter().filter(|vault| vault.writable) {
            if let Task::Relocate(at) = &sheet.task
                && at.share != vault.share
            {
                continue;
            }
            let at = Location::vault(vault.share.clone());
            targets.push(Target {
                blocked: blocked(vaults, &sheet.task, &at, access.allowed, access.limits),
                at,
                depth: 0,
                name: vault.name.clone(),
                mark: (marks::symbol_of(vault.icon), marks::shade_of(vault.color)),
            });
            if let Some(tree) = vaults.folders(&vault.share) {
                for (depth, folder) in tree.walk() {
                    let at = folder.location();
                    targets.push(Target {
                        blocked: blocked(vaults, &sheet.task, &at, access.allowed, access.limits),
                        at,
                        depth,
                        name: folder.name.clone(),
                        mark: folder_mark(),
                    });
                }
            }
        }
        targets
    }
}

fn blocked(
    vaults: &Vaults,
    task: &Task,
    at: &Location,
    allowed: bool,
    limits: proton_vaults::FolderLimits,
) -> Option<Label> {
    match task {
        Task::Move(moving) => {
            if moving
                .entries
                .iter()
                .all(|entry| entry.share == at.share && entry.folder == at.folder)
            {
                return Some(tr!("proton.pass.here"));
            }
            (!at.is_vault() && !allowed).then(|| tr!("proton.pass.plan-folders"))
        }
        Task::Relocate(folder) => {
            let tree = vaults.folders(&folder.share)?;
            let moved = folder.folder.as_ref()?;
            let reason = tree.move_block(moved, at.folder.as_ref(), limits)?;
            Some(match reason {
                MoveBlock::Here => tr!("proton.pass.here"),
                MoveBlock::Inside => tr!("proton.pass.into-itself"),
                MoveBlock::Children => tr!("proton.pass.limit-children"),
                MoveBlock::Depth => tr!("proton.pass.move-depth"),
            })
        }
        Task::Create(_) | Task::Rename(_) | Task::Delete(_) => None,
    }
}

pub(crate) fn limit_reason(limit: FolderLimit) -> Label {
    match limit {
        FolderLimit::Count => tr!("proton.pass.limit-count"),
        FolderLimit::Children => tr!("proton.pass.limit-children"),
        FolderLimit::Depth => tr!("proton.pass.limit-depth"),
    }
}

pub(crate) fn folder_mark() -> (MaterialSymbol, Color) {
    (MaterialSymbol::FOLDER, palette().text_muted)
}

pub(crate) fn place(vaults: &Vaults, at: &Location) -> String {
    let vault = vaults
        .vault(&at.share)
        .map(|vault| vault.name.clone())
        .unwrap_or_default();
    std::iter::once(vault)
        .chain(
            vaults
                .path(at)
                .into_iter()
                .map(|folder| folder.name.clone()),
        )
        .collect::<Vec<_>>()
        .join(" › ")
}

fn folder_name(vaults: &Vaults, at: &Location) -> String {
    vaults
        .folder(at)
        .map(|folder| folder.name.clone())
        .unwrap_or_default()
}

fn moving_title(vaults: &Vaults, moving: &Moving) -> Label {
    match (&moving.from, moving.entries.as_slice()) {
        (Some(from), _) => tr!(
            "proton.pass.move-from",
            name = folder_name(vaults, from).as_str()
        ),
        (None, [entry]) => tr!("proton.pass.move-named", name = entry.title.as_str()),
        (None, entries) => tr!("proton.pass.move-count", count = &entries.len().to_string()),
    }
}
