use std::path::Path;
use std::sync::Arc;

use files_core::Location;
use files_vfs::Task as Job;
use rikka_app::prelude::*;
use rikka_file_admin::Admin;

use crate::browsing::{After, Browsing, Commands, Finished, Sheet};
use crate::window::{Dialog, WindowState};
use crate::wording;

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

    pub(super) fn restore(&mut self) {
        let items = self.tabs.active().selection();
        self.run(Job::Restore { items });
    }

    pub(super) fn empty_trash(&mut self) {
        let items = self.tabs.active().everything();
        self.show_sheet(Sheet::ConfirmDelete {
            items,
            admin: false,
        });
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

    pub(crate) fn accept(&mut self) {
        match self.dialog.showing() {
            Some(Dialog::Sheet(_)) => self.confirm_sheet(),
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
            None => {}
        }
    }

    pub(crate) fn dismiss(&mut self) {
        if self.format_running() {
            skip_view();
            return;
        }
        self.dialog.dismiss();
    }

    pub(super) fn job_finished(&mut self, finished: Finished) {
        let Finished { outcome, after } = finished;
        let retry = match after {
            After::Nothing => None,
            After::Retry(asking) => Some(asking),
            After::Journal(journal, elevating) => {
                self.settle_job(journal, elevating, &outcome);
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
        if let (Some(failure), Some(asking)) = (outcome.failures.first(), retry)
            && let files_vfs::Error::Locked { wrong, .. } = &failure.error
        {
            self.ask_password(asking, *wrong);
            self.refresh_active();
            return;
        }
        self.report(&outcome);
        self.refresh_active();
    }
}
