use files_core::{Location, ViewMode};
use files_undo::Direction;
use rikka_app::prelude::*;
use rikka_ui::Command as Standard;

use crate::browser::Column;
use crate::browsing::{Browsing, Commands, Rows, keys};
use crate::devices::{Command, Devices};
use crate::places::Device;
use crate::services::ViewOption;
use crate::wording;

pub(crate) const VIEW_MODES: [ViewMode; 2] = [ViewMode::Icons, ViewMode::Details];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Creating {
    Folders,
    Anything,
}

pub(crate) fn open_with<B: Browsing>(owner: &B, rows: &mut Rows) {
    if !owner.tab().at().is_local() {
        return;
    }
    let Some(entry) = owner.tab().selected_entries().first().copied() else {
        return;
    };
    let mut handlers = Rows::default();
    let services = owner.services();
    let applications = services.applications();
    let offered = applications.for_type(&entry.mime, &services.mime);
    for application in &offered.all {
        let id = application.id.clone();
        handlers.choice(
            application.name.as_str(),
            offered
                .default
                .is_some_and(|chosen| chosen.id == application.id),
            move |owner: &mut B| owner.open_with(&id),
        );
    }
    handlers.rule();
    handlers.command(
        tr!("files.menu.desktop-default"),
        MaterialSymbol::OPEN_IN_NEW,
        B::open_with_desktop,
    );
    rows.branch(tr!("files.menu.open-with"), MaterialSymbol::APPS, handlers);
}

pub(crate) fn editing<B: Browsing>(owner: &B, rows: &mut Rows) {
    let tab = owner.tab();
    let allows = tab.selection_allows();
    if allows.rename {
        rows.keyed(
            tr!("files.menu.cut"),
            MaterialSymbol::CONTENT_CUT,
            Standard::Cut.chord().to_string(),
            B::cut,
        );
    }
    rows.keyed(
        tr!("files.menu.copy"),
        MaterialSymbol::CONTENT_COPY,
        Standard::Copy.chord().to_string(),
        B::copy,
    );
    copy_path::<B>(rows);
    if allows.rename && tab.chosen_count() == 1 {
        rows.keyed(
            tr!("files.menu.rename"),
            MaterialSymbol::DRIVE_FILE_RENAME_OUTLINE,
            Standard::Rename.chord().to_string(),
            B::begin_rename,
        );
    }
    rows.rule();
}

pub(crate) fn creation<B: Browsing>(owner: &B, rows: &mut Rows, creating: Creating) {
    if !owner.tab().folder_allows().create {
        return;
    }
    rows.keyed(
        tr!("files.menu.new-folder"),
        MaterialSymbol::CREATE_NEW_FOLDER,
        keys::label(keys::NEW_FOLDER),
        |owner: &mut B| owner.create(true),
    );
    if creating == Creating::Anything {
        rows.command(
            tr!("files.menu.new-file"),
            MaterialSymbol::NOTE_ADD,
            |owner: &mut B| owner.create(false),
        );
    }
    rows.rule();
}

pub(crate) fn removal<B: Browsing>(owner: &B, rows: &mut Rows) {
    let allows = owner.tab().selection_allows();
    if allows.trash {
        rows.keyed(
            tr!("files.menu.trash"),
            MaterialSymbol::DELETE,
            Standard::Delete.chord().to_string(),
            B::trash,
        );
    }
    if allows.delete {
        rows.keyed(
            tr!("files.menu.delete"),
            MaterialSymbol::DELETE_FOREVER,
            keys::label(keys::DELETE_FOREVER),
            B::confirm_delete,
        );
    }
    rows.rule();
}

pub(crate) fn pin_selection<B: Browsing>(owner: &B, rows: &mut Rows) {
    if !owner.tab().any_folder_selected() {
        return;
    }
    rows.command(
        tr!("files.menu.pin"),
        MaterialSymbol::PUSH_PIN,
        B::pin_selection,
    );
    rows.rule();
}

pub(crate) fn properties<B: Browsing>(rows: &mut Rows) {
    rows.keyed(
        tr!("files.menu.properties"),
        MaterialSymbol::INFO,
        Standard::Properties.chord().to_string(),
        B::show_properties,
    );
}

pub(crate) fn paste<B: Browsing>(owner: &B, rows: &mut Rows, pastable: bool) {
    if !owner.tab().folder_allows().write || !pastable {
        return;
    }
    rows.keyed(
        tr!("files.menu.paste"),
        MaterialSymbol::CONTENT_PASTE,
        Standard::Paste.chord().to_string(),
        B::paste,
    );
    rows.rule();
}

pub(crate) fn reversal<B: Browsing>(owner: &B, rows: &mut Rows) {
    if let Some(kind) = owner.reversible(Direction::Undo) {
        rows.keyed(
            wording::undo(kind),
            MaterialSymbol::UNDO,
            Standard::Undo.chord().to_string(),
            B::undo,
        );
    }
    if let Some(kind) = owner.reversible(Direction::Redo) {
        rows.keyed(
            wording::redo(kind),
            MaterialSymbol::REDO,
            Standard::Redo.chord().to_string(),
            B::redo,
        );
    }
    rows.rule();
}

pub(crate) fn arrangement<B: Browsing>(owner: &B, rows: &mut Rows) {
    let mut sorting = Rows::default();
    sort_keys(owner, &mut sorting);
    rows.branch(tr!("files.menu.sort"), MaterialSymbol::SORT, sorting);
    let mut viewing = Rows::default();
    view_modes(owner, &mut viewing);
    rows.branch(tr!("files.menu.view"), MaterialSymbol::GRID_VIEW, viewing);
    rows.toggle(
        tr!("files.menu.hidden"),
        MaterialSymbol::VISIBILITY,
        owner.services().is_on(ViewOption::Hidden),
        B::toggle_hidden,
    );
    rows.rule();
}

pub(crate) fn sorting<B: Browsing>(owner: &B, rows: &mut Rows) {
    sort_keys(owner, rows);
    rows.rule();
    view_modes(owner, rows);
}

fn sort_keys<B: Browsing>(owner: &B, rows: &mut Rows) {
    let sorted = owner.tab().sorting().key;
    for key in Column::ALL.map(Column::sort_key) {
        rows.choice(
            wording::sort_key(key),
            sorted == key,
            move |owner: &mut B| owner.sort_listing(key),
        );
    }
}

fn view_modes<B: Browsing>(owner: &B, rows: &mut Rows) {
    let shown = owner.tab().mode();
    for mode in VIEW_MODES {
        rows.choice(
            wording::view_mode(mode),
            shown == mode,
            move |owner: &mut B| owner.view_as(mode),
        );
    }
}

pub(crate) fn here<B: Browsing>(owner: &B, rows: &mut Rows) {
    copy_path::<B>(rows);
    pin_here(owner, rows);
}

pub(crate) fn pin_here<B: Browsing>(owner: &B, rows: &mut Rows) {
    let at = owner.tab().at();
    if at.to_path().is_none() {
        return;
    }
    match owner.services().is_pinned(at) {
        true => rows.command(
            tr!("files.menu.unpin"),
            MaterialSymbol::KEEP_OFF,
            B::unpin_here,
        ),
        false => rows.command(tr!("files.menu.pin"), MaterialSymbol::PUSH_PIN, B::pin_here),
    }
}

pub(crate) fn place_pin<B: Browsing>(rows: &mut Rows, at: Location, pinned: bool) {
    if pinned {
        rows.command(
            tr!("files.menu.unpin"),
            MaterialSymbol::KEEP_OFF,
            move |owner: &mut B| owner.unpin(&at),
        );
    } else if at.is_local() {
        rows.command(
            tr!("files.menu.pin"),
            MaterialSymbol::PUSH_PIN,
            move |owner: &mut B| owner.pin(&at),
        );
    }
}

pub(crate) fn device_commands(rows: &mut Rows, device: &Device) {
    let id = &device.id;
    if device.actions.mount {
        device_command(
            rows,
            tr!("files.menu.mount"),
            MaterialSymbol::HARD_DRIVE,
            Command::Mount {
                id: id.clone(),
                open: true,
            },
        );
    }
    if device.actions.unmount {
        device_command(
            rows,
            tr!("files.menu.unmount"),
            MaterialSymbol::EJECT,
            Command::Unmount(id.clone()),
        );
    }
    if device.actions.eject {
        device_command(
            rows,
            tr!("files.menu.eject"),
            MaterialSymbol::EJECT,
            Command::Eject(id.clone()),
        );
    }
    if device.actions.lock {
        device_command(
            rows,
            tr!("files.menu.lock"),
            MaterialSymbol::LOCK,
            Command::Lock(id.clone()),
        );
    }
}

pub(crate) fn device_command(
    rows: &mut Rows,
    label: Label,
    symbol: MaterialSymbol,
    command: Command,
) {
    rows.command(label, symbol, move |devices: &mut Devices| {
        devices.run(command.clone());
    });
}

fn copy_path<B: Browsing>(rows: &mut Rows) {
    rows.keyed(
        tr!("files.menu.copy-path"),
        MaterialSymbol::LINK,
        keys::label(keys::COPY_PATH),
        B::copy_path,
    );
}
