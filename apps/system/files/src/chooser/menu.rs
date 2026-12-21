use std::process::Command as Process;

use files_dialog::Kind;
use files_ipc::Reveal;
use rikka_app::prelude::*;
use rikka_ui::Command as Standard;

use crate::browsing::items::{self, Creating};
use crate::browsing::{Browsing, Menu, Rows};
use crate::chooser::dialog::Dialog;
use crate::wording;

const MANAGER: &str = "rikka-files";
const ACTIVATION_TOKEN: &str = "XDG_ACTIVATION_TOKEN";

impl Dialog {
    pub(crate) fn menu_items(&self, menu: Menu) -> Vec<MenuItem> {
        let mut rows = Rows::default();
        match menu {
            Menu::Context { .. } if self.tab.chosen_count() > 0 => self.selection_items(&mut rows),
            Menu::Context { pastable, .. } => self.folder_items(&mut rows, pastable),
            Menu::Places { index, .. } => self.place_items(&mut rows, index),
        }
        rows.finish()
    }

    fn creating(&self) -> Creating {
        match self.ask.directory {
            true => Creating::Folders,
            false => Creating::Anything,
        }
    }

    fn selection_items(&self, rows: &mut Rows) {
        if self
            .tab
            .only_selected()
            .is_some_and(|row| row.is_directory())
        {
            rows.command(
                tr!("files.menu.open"),
                MaterialSymbol::FOLDER_OPEN,
                Dialog::open_selected,
            );
        }
        if self.chooses_selection() {
            rows.command(
                self.accept_label(),
                MaterialSymbol::CHECK_CIRCLE,
                Dialog::accept,
            );
        }
        items::open_with(self, rows);
        if self.tab.at().is_local() {
            rows.command(
                tr!("files.menu.show-in-files"),
                MaterialSymbol::DRIVE_FILE_MOVE,
                Dialog::show_in_files,
            );
        }
        rows.rule();
        items::editing(self, rows);
        items::creation(self, rows, self.creating());
        items::removal(self, rows);
        items::pin_selection(self, rows);
        items::properties::<Dialog>(rows);
    }

    fn chooses_selection(&self) -> bool {
        let tab = &self.tab;
        match self.ask.kind {
            Kind::Open if self.ask.directory => tab.any_folder_selected(),
            Kind::Open => tab
                .selected_entries()
                .iter()
                .any(|entry| !entry.is_directory()),
            Kind::Save => tab.only_selected().is_some_and(|row| !row.is_directory()),
            Kind::SaveInto => false,
        }
    }

    fn folder_items(&self, rows: &mut Rows, pastable: bool) {
        items::creation(self, rows, self.creating());
        items::paste(self, rows, pastable);
        items::reversal(self, rows);
        items::arrangement(self, rows);
        if self.tab.at().is_local() {
            rows.command(
                tr!("files.menu.show-in-files"),
                MaterialSymbol::DRIVE_FILE_MOVE,
                Dialog::show_folder_in_files,
            );
        }
        items::here(self, rows);
        rows.rule();
        if self.ask.kind == Kind::Open && self.ask.multiple {
            rows.keyed(
                tr!("files.menu.select-all"),
                MaterialSymbol::CHECK,
                Standard::SelectAll.chord().to_string(),
                Dialog::select_all,
            );
        }
        rows.keyed(
            tr!("files.menu.refresh"),
            MaterialSymbol::REFRESH,
            Standard::Refresh.chord().to_string(),
            Dialog::refresh,
        );
    }

    fn place_items(&self, rows: &mut Rows, index: usize) {
        let Some(row) = self.services.row(index) else {
            return;
        };
        if row.at.is_some() {
            rows.command(
                tr!("files.menu.open"),
                MaterialSymbol::FOLDER_OPEN,
                move |dialog: &mut Dialog| dialog.open_place(index),
            );
        }
        if let Some(device) = row.device() {
            rows.rule();
            items::device_commands(rows, device);
            return;
        }
        let pinned = row.is_pin();
        let Some(at) = row.at else {
            return;
        };
        rows.rule();
        items::place_pin::<Dialog>(rows, at, pinned);
    }

    pub(crate) fn open_selected(&mut self) {
        if let Some(index) = self.tab.first_chosen() {
            self.open(index);
        }
    }

    pub(crate) fn show_in_files(&mut self) {
        self.reveal(Reveal::Items(self.tab.selection()));
    }

    pub(crate) fn show_folder_in_files(&mut self) {
        self.reveal(Reveal::Folders(vec![self.tab.at().clone()]));
    }

    fn reveal(&self, reveal: Reveal) {
        if reveal.targets().is_empty() {
            return;
        }
        spawn_blocking(
            move || show(&reveal),
            |dialog: &mut Dialog, revealed: rikka_open::Result<()>| match revealed {
                Ok(()) => skip_view(),
                Err(error) => dialog.fail(wording::launch(&error)),
            },
        );
    }
}

fn show(reveal: &Reveal) -> rikka_open::Result<()> {
    let token = rikka_app::activation_token().unwrap_or_default();
    let Err(error) = files_ipc::show(reveal, &token) else {
        return Ok(());
    };
    tracing::debug!(%error, "no file manager took the request, starting {MANAGER}");
    let mut manager = Process::new(MANAGER);
    manager.args(launched(reveal));
    if !token.is_empty() {
        manager.env(ACTIVATION_TOKEN, token);
    }
    rikka_open::spawn_detached(&mut manager).map(drop)
}

fn launched(reveal: &Reveal) -> Vec<String> {
    let uris: Vec<String> = reveal
        .targets()
        .iter()
        .map(|at| at.as_str().to_owned())
        .collect();
    if Reveal::classify(&uris).as_ref() == Some(reveal) {
        return uris;
    }
    reveal
        .destination()
        .map_or(uris, |(folder, _)| vec![folder.as_str().to_owned()])
}
