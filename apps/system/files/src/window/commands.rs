use std::path::Path;
use std::sync::Arc;

use files_core::Location;
use files_undo::Step;
use files_vfs::{Privileged, Task as Job, Vfs};
use rikka_app::prelude::*;
use rikka_file_admin::Admin;
use rikka_file_operations::{Resolution, Store as _};

use crate::clipboard;
use crate::rename::RenameOutcome;
use crate::window::jobs::{After, Finished};
use crate::window::undo::Journal;
use crate::window::{Dialog, Elevation, WindowState, properties};
use crate::wording;

#[derive(Debug)]
pub(crate) struct Elevating {
    tab: u64,
    at: Location,
    store: Arc<Privileged>,
}

struct Elevated {
    elevation: Elevation,
    folder: Location,
    landed: Result<(Location, Arc<Admin>), files_vfs::Error>,
}

impl Elevation {
    fn perform(&self, vfs: Arc<Vfs>) -> Result<(Location, Arc<Admin>), files_vfs::Error> {
        let store = Privileged::new(vfs, None);
        let (Self::Create { at, .. } | Self::Rename { at, .. }) = self;
        store.elevate(at)?;
        let landed = match self {
            Self::Create { at, folder } => store.create(at, *folder).map(|()| at.clone()),
            Self::Rename { at, name } => store.rename(at, name),
        }?;
        let admin = store
            .session()
            .ok_or_else(|| files_vfs::Error::Denied { at: at.clone() })?;
        Ok((landed, admin))
    }
}

impl WindowState {
    pub(super) fn open_selected(&mut self) {
        if let Some(index) = self.tabs.active().first_chosen() {
            self.open(index);
        }
    }

    pub(super) fn open_selected_tabs(&mut self) {
        for at in self.tabs.active().selected_folders() {
            self.open_tab(at, false);
        }
    }

    pub(crate) fn open_with(&mut self, id: &str) {
        let targets = self.tabs.active().selection();
        let applications = self.services.applications();
        let Some(application) = applications.get(id) else {
            return;
        };
        if let Err(error) = files_open::launch(application, &targets) {
            self.fail(wording::launch(&error));
        }
    }

    pub(crate) fn open_with_desktop(&mut self) {
        if let Err(error) = files_open::open_with_desktop(&self.tabs.active().selection()) {
            self.fail(wording::launch(&error));
        }
    }

    pub(super) fn open_terminal_here(&mut self) {
        if let Some(folder) = self.tabs.active().at().to_path() {
            self.open_terminal(&folder);
        }
    }

    pub(super) fn open_terminal_in_selection(&mut self) {
        if let Some(folder) = self
            .tabs
            .active()
            .selected_folders()
            .first()
            .and_then(Location::to_path)
        {
            self.open_terminal(&folder);
        }
    }

    fn open_terminal(&mut self, folder: &Path) {
        let folder = folder.to_path_buf();
        spawn_blocking(
            move || files_open::open_terminal(&folder),
            |window: &mut WindowState, opened: rikka_open::Result<()>| {
                if let Err(error) = opened {
                    window.fail(wording::launch(&error));
                }
            },
        );
    }

    pub(super) fn copy(&mut self) {
        clipboard::publish(&self.tabs.active().selection(), false);
    }

    pub(super) fn cut(&mut self) {
        if self.tabs.active().selection_allows().rename {
            clipboard::publish(&self.tabs.active().selection(), true);
        }
    }

    pub(super) fn paste(&mut self) {
        if !self.tabs.active().folder_allows().write {
            return;
        }
        let into = self.tabs.active().at().clone();
        if let Some(job) = clipboard::paste(into) {
            self.run(job);
        }
    }

    pub(super) fn trash(&mut self) {
        let tab = self.tabs.active();
        if tab.chosen_count() == 0 || !tab.selection_allows().trash {
            return;
        }
        let items = tab.selection();
        self.run(Job::Trash { items });
    }

    pub(super) fn discard(&mut self) {
        match self.tabs.active().selection_allows().trash {
            true => self.trash(),
            false => self.confirm_delete(),
        }
    }

    pub(super) fn restore(&mut self) {
        let items = self.tabs.active().selection();
        self.run(Job::Restore { items });
    }

    pub(super) fn confirm_delete(&mut self) {
        let tab = self.tabs.active();
        let allows = tab.selection_allows();
        if tab.chosen_count() == 0 || !allows.delete {
            return;
        }
        let items = tab.selection();
        let admin = allows.admin && tab.admin().is_none();
        self.dialog.show(Dialog::ConfirmDelete { items, admin });
    }

    pub(super) fn empty_trash(&mut self) {
        let items = self.tabs.active().everything();
        self.dialog.show(Dialog::ConfirmDelete {
            items,
            admin: false,
        });
    }

    pub(super) fn show_properties(&mut self) {
        if let Some(properties) = properties::dialog(&self.services, self.tabs.active()) {
            self.dialog.show(properties);
        }
    }

    pub(super) fn create(&mut self, folder: bool) {
        let at = self.tabs.active().fresh_child(&self.services.vfs, folder);
        let store = self.store();
        match store.create(&at, folder) {
            Ok(()) => self.created(&at, folder),
            Err(files_vfs::Error::Denied { .. }) if store.can_elevate() && at.is_local() => {
                self.dialog
                    .show(Dialog::Elevate(Elevation::Create { at, folder }));
            }
            Err(error) => self.fail(wording::failure(&error)),
        }
    }

    fn created(&mut self, at: &Location, folder: bool) {
        self.record(match folder {
            true => Step::new_folder(at.clone()),
            false => Step::new_file(at.clone()),
        });
        self.tabs.active_mut().begin_naming(at, folder);
        self.refresh_and_select(at.clone());
    }

    pub(crate) fn rename_to(&mut self, typed: &str) {
        let store = self.store();
        let outcome = self
            .tabs
            .active_mut()
            .commit_rename(typed, |at, name| store.rename(at, name));
        match outcome {
            RenameOutcome::Renamed { from, to } => {
                self.record(Step::renamed(from, to.clone()));
                self.refresh_and_select(to);
            }
            RenameOutcome::Refused {
                at,
                name,
                error: files_vfs::Error::Denied { .. },
            } if store.can_elevate() && at.is_local() => {
                self.tabs.active_mut().end_rename();
                self.dialog
                    .show(Dialog::Elevate(Elevation::Rename { at, name }));
            }
            RenameOutcome::Refused { error, .. } => self.fail(wording::failure(&error)),
            RenameOutcome::Nothing => {}
        }
    }

    fn elevate_chosen(&mut self, elevation: Elevation) {
        self.dismiss();
        let vfs = Arc::clone(&self.services.vfs);
        let id = self.tabs.active_id();
        let folder = self.tabs.active().at().clone();
        spawn_blocking(
            move || Elevated {
                landed: elevation.perform(vfs),
                elevation,
                folder,
            },
            move |window: &mut WindowState, elevated: Elevated| window.elevated(id, elevated),
        );
    }

    fn elevated(&mut self, id: u64, elevated: Elevated) {
        let Elevated {
            elevation,
            folder,
            landed,
        } = elevated;
        let (landed, admin) = match landed {
            Ok(landed) => landed,
            Err(files_vfs::Error::Denied { .. }) => {
                skip_view();
                return;
            }
            Err(error) => {
                self.fail(wording::failure(&error));
                return;
            }
        };
        let Some(tab) = self.tabs.by_id_mut(id) else {
            return;
        };
        tab.hold_admin(admin, &folder);
        if self.tabs.active_id() != id {
            return;
        }
        match elevation {
            Elevation::Create { folder, .. } => self.created(&landed, folder),
            Elevation::Rename { at, .. } => {
                self.record(Step::renamed(at, landed.clone()));
                self.refresh_and_select(landed);
            }
        }
    }

    pub(crate) fn open_as_admin(&mut self) {
        let id = self.tabs.active_id();
        let here = self.tabs.active().at().clone();
        let Some(privileged) = here.privileged() else {
            return;
        };
        let vfs = Arc::clone(&self.services.vfs);
        spawn_blocking(
            move || vfs.grant_admin(),
            move |window: &mut WindowState,
                  granted: Result<Arc<Admin>, rikka_file_admin::Error>| {
                match granted {
                    Ok(admin) => window.admitted(id, &here, privileged.clone(), admin),
                    Err(rikka_file_admin::Error::Dismissed) => skip_view(),
                    Err(error) => window.fail(error.to_string()),
                }
            },
        );
    }

    fn admitted(&mut self, id: u64, here: &Location, privileged: Location, admin: Arc<Admin>) {
        let Some(tab) = self.tabs.by_id_mut(id) else {
            return;
        };
        if tab.at() != here {
            return;
        }
        tab.hold_admin(admin, here);
        self.go(id, privileged);
    }

    fn refresh_and_select(&mut self, at: Location) {
        self.tabs.active_mut().select_on_arrival(vec![at]);
        self.refresh_active();
    }

    pub(crate) fn accept(&mut self) {
        match self.dialog.showing() {
            Some(Dialog::ConfirmDelete { items, admin }) => {
                let job = Job::Delete {
                    items: items.clone(),
                };
                let elevate = *admin;
                self.dismiss();
                self.launch(job, elevate);
            }
            Some(Dialog::Elevate(elevation)) => {
                let elevation = elevation.clone();
                self.elevate_chosen(elevation);
            }
            Some(Dialog::ConfirmRun { program }) => {
                let started = program.to_path().map(|path| files_open::run(&path));
                self.dismiss();
                if let Some(Err(error)) = started {
                    self.fail(wording::launch(&error));
                }
            }
            Some(Dialog::Compress(_)) => self.pack(),
            Some(Dialog::Convert(_)) => self.convert_chosen(),
            Some(Dialog::CompressVideo(_)) => self.compress_video(),
            Some(Dialog::Password { .. }) => self.unlock(),
            Some(Dialog::Format(_)) => self.advance_format(),
            _ => {}
        }
    }

    pub(crate) fn dismiss(&mut self) {
        if self.format_running() {
            skip_view();
            return;
        }
        self.dialog.dismiss();
    }

    pub(super) fn run(&mut self, job: Job) {
        self.launch(job, false);
    }

    fn launch(&mut self, job: Job, elevate: bool) {
        let store = self.store();
        let operation = rikka_file_operations::run(Arc::clone(&store), job);
        if elevate {
            operation.resolve(Resolution::Elevate, true);
        }
        let journal = Journal::Record(operation.kind());
        let elevating = self.elevating(store);
        self.jobs.run(operation, After::Journal(journal, elevating));
    }

    pub(super) fn store(&self) -> Arc<Privileged> {
        Arc::new(Privileged::new(
            Arc::clone(&self.services.vfs),
            self.tabs.active().admin(),
        ))
    }

    pub(super) fn elevating(&self, store: Arc<Privileged>) -> Elevating {
        Elevating {
            tab: self.tabs.active_id(),
            at: self.tabs.active().at().clone(),
            store,
        }
    }

    fn settle_elevation(&mut self, elevating: Elevating) {
        let Elevating { tab, at, store } = elevating;
        if let (Some(admin), Some(tab)) = (store.session(), self.tabs.by_id_mut(tab)) {
            tab.hold_admin(admin, &at);
        }
    }

    pub(super) fn job_finished(&mut self, finished: Finished) {
        let Finished { outcome, after } = finished;
        let retry = match after {
            After::Nothing => None,
            After::Retry(asking) => Some(asking),
            After::Journal(journal, elevating) => {
                self.settle_elevation(elevating);
                self.write_journal(journal, &outcome);
                None
            }
            After::ShowWallpaper(library) => {
                self.wallpaper_copied(&library, &outcome);
                None
            }
        };
        if self.tabs.is_empty() {
            return;
        }
        if let Some(failure) = outcome.failures.first() {
            if let (files_vfs::Error::Locked { wrong, .. }, Some(asking)) = (&failure.error, retry)
            {
                self.ask_password(asking, *wrong);
                self.refresh_active();
                return;
            }
            let first = wording::failure(&failure.error);
            self.fail(match outcome.failures.len() {
                1 => first,
                count => tr!("files.error.and-more", first = &first, count = count - 1).to_string(),
            });
        }
        self.refresh_active();
    }
}
