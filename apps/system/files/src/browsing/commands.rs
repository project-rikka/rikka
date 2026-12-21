use std::sync::Arc;

use files_core::{Location, SortKey, ViewMode};
use files_undo::{Direction, Kind, Step};
use files_vfs::{Operation, Outcome, Privileged, Task as Job, Vfs};
use rikka_app::prelude::*;
use rikka_file_admin::Admin;
use rikka_file_operations::{Resolution, Store as _};

use crate::browsing::Browsing;
use crate::browsing::jobs::After;
use crate::browsing::sheets::{self, Sheet};
use crate::browsing::undo::{Journal, Reversing};
use crate::rename::RenameOutcome;
use crate::services::ViewOption;
use crate::{clipboard, wording};

#[derive(Clone, Debug)]
pub(crate) enum Elevation {
    Create { at: Location, folder: bool },
    Rename { at: Location, name: String },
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

pub(crate) trait Commands: Browsing {
    fn run(&mut self, job: Job) {
        launch(self, job, false);
    }

    fn settle_job(&mut self, journal: Journal, elevating: Option<Elevating>, outcome: &Outcome) {
        if let Some(Elevating { tab, at, store }) = elevating
            && let (Some(admin), Some(tab)) = (store.session(), self.tab_by_id(tab))
        {
            tab.hold_admin(admin, &at);
        }
        match journal {
            Journal::Record(kind) => {
                if let Some(step) = Step::from_outcome(kind, outcome) {
                    record(self, step);
                }
            }
            Journal::Reverse(reversing) => {
                let origin = reversing.tab();
                reversing.finish(outcome);
                if let Some(tab) = self.tab_by_id(origin) {
                    tab.select_landed(outcome);
                }
            }
        }
    }

    fn report(&mut self, outcome: &Outcome) {
        let Some(failure) = outcome.failures.first() else {
            return;
        };
        let first = wording::failure(&failure.error);
        let reason = match outcome.failures.len() {
            1 => first,
            count => tr!("files.error.and-more", first = &first, count = count - 1).to_string(),
        };
        self.fail(reason);
    }

    fn copy(&mut self) {
        clipboard::publish(&self.tab().selection(), false);
    }

    fn cut(&mut self) {
        if self.tab().selection_allows().rename {
            clipboard::publish(&self.tab().selection(), true);
        }
    }

    fn copy_path(&mut self) {
        let tab = self.tab();
        let chosen = tab.selection();
        let shown = match chosen.is_empty() {
            true => vec![tab.at().clone()],
            false => chosen,
        };
        let paths: Vec<String> = shown.iter().map(|at| at.unprivileged().display()).collect();
        clipboard::publish_text(&paths.join("\n"));
    }

    fn paste(&mut self) {
        if !self.tab().folder_allows().write {
            return;
        }
        let into = self.tab().at().clone();
        if let Some(job) = clipboard::paste(into) {
            self.run(job);
        }
    }

    fn trash(&mut self) {
        let tab = self.tab();
        if tab.chosen_count() == 0 || !tab.selection_allows().trash {
            return;
        }
        let items = tab.selection();
        self.run(Job::Trash { items });
    }

    fn discard(&mut self) {
        match self.tab().selection_allows().trash {
            true => self.trash(),
            false => self.confirm_delete(),
        }
    }

    fn confirm_delete(&mut self) {
        let tab = self.tab();
        let allows = tab.selection_allows();
        if tab.chosen_count() == 0 || !allows.delete {
            return;
        }
        let items = tab.selection();
        let admin = allows.admin && tab.admin().is_none();
        self.show_sheet(Sheet::ConfirmDelete { items, admin });
    }

    fn confirm_sheet(&mut self) {
        let Some(sheet) = self.sheet().cloned() else {
            return;
        };
        self.close_sheet();
        match sheet {
            Sheet::ConfirmDelete { items, admin } => launch(self, Job::Delete { items }, admin),
            Sheet::Elevate(elevation) => elevate(self, elevation),
            Sheet::Properties { .. } => {}
        }
    }

    fn show_properties(&mut self) {
        if let Some(sheet) = sheets::properties(self.services(), self.tab()) {
            self.show_sheet(sheet);
        }
    }

    fn begin_rename(&mut self) {
        self.tab_mut().begin_rename();
    }

    fn end_rename(&mut self) {
        self.tab_mut().end_rename();
    }

    fn create(&mut self, folder: bool) {
        if !self.tab().folder_allows().create {
            return;
        }
        let at = self.tab().fresh_child(&self.services().vfs, folder);
        let store = store(self);
        match store.create(&at, folder) {
            Ok(()) => created(self, &at, folder),
            Err(files_vfs::Error::Denied { .. }) if may_elevate(self, &store, &at) => {
                self.show_sheet(Sheet::Elevate(Elevation::Create { at, folder }));
            }
            Err(error) => self.fail(wording::failure(&error)),
        }
    }

    fn rename_to(&mut self, typed: &str) {
        let store = store(self);
        let outcome = self
            .tab_mut()
            .commit_rename(typed, |at, name| store.rename(at, name));
        match outcome {
            RenameOutcome::Renamed { from, to } => {
                record(self, Step::renamed(from, to.clone()));
                refresh_and_select(self, to);
            }
            RenameOutcome::Refused {
                at,
                name,
                error: files_vfs::Error::Denied { .. },
            } if may_elevate(self, &store, &at) => {
                self.tab_mut().end_rename();
                self.show_sheet(Sheet::Elevate(Elevation::Rename { at, name }));
            }
            RenameOutcome::Refused { error, .. } => self.fail(wording::failure(&error)),
            RenameOutcome::Nothing => {}
        }
    }

    fn open_with(&mut self, id: &str) {
        let targets = self.tab().selection();
        let applications = self.services().applications();
        let Some(application) = applications.get(id) else {
            return;
        };
        if let Err(error) = files_open::launch(application, &targets) {
            self.fail(wording::launch(&error));
        }
    }

    fn open_with_desktop(&mut self) {
        if let Err(error) = files_open::open_with_desktop(&self.tab().selection()) {
            self.fail(wording::launch(&error));
        }
    }

    fn pin(&mut self, at: &Location) {
        let saved = files_places::add(at, None);
        self.bookmarks_saved(saved);
    }

    fn unpin(&mut self, at: &Location) {
        let saved = files_places::remove(at);
        self.bookmarks_saved(saved);
    }

    fn pin_here(&mut self) {
        let at = self.tab().at().clone();
        self.pin(&at);
    }

    fn unpin_here(&mut self) {
        let at = self.tab().at().clone();
        self.unpin(&at);
    }

    fn pin_selection(&mut self) {
        for at in self.tab().selected_folders() {
            self.pin(&at);
        }
    }

    fn bookmarks_saved(&mut self, saved: std::io::Result<()>) {
        if let Err(error) = saved {
            self.fail(wording::bookmarks(&error));
        }
        self.services().reload_places();
    }

    fn toggle_hidden(&mut self) {
        self.services().toggle(ViewOption::Hidden);
    }

    fn view_as(&mut self, mode: ViewMode) {
        let (tab, services) = self.browsed();
        tab.view(mode, services);
        tab.refresh_thumbnails(services);
    }

    fn sort_listing(&mut self, key: SortKey) {
        let (tab, services) = self.browsed();
        tab.sort_by(key, services);
        tab.rebuild(services);
        tab.refresh_thumbnails(services);
    }

    fn undo(&mut self) {
        reverse(self, Direction::Undo);
    }

    fn redo(&mut self) {
        reverse(self, Direction::Redo);
    }

    fn reversible(&self, direction: Direction) -> Option<Kind> {
        if self.jobs().showing().is_some() {
            return None;
        }
        self.services().history.borrow().next(direction)
    }
}

impl<B: Browsing> Commands for B {}

fn store<B: Browsing>(owner: &B) -> Arc<Privileged> {
    Arc::new(Privileged::new(
        Arc::clone(&owner.services().vfs),
        owner.tab().admin(),
    ))
}

fn may_elevate<B: Browsing>(owner: &B, store: &Privileged, at: &Location) -> bool {
    owner.tab().elevates() && store.can_elevate() && at.is_local()
}

fn operate<B: Browsing>(owner: &B, job: Job) -> (Operation, Option<Elevating>) {
    let tab = owner.tab();
    if !tab.elevates() {
        let vfs = Arc::clone(&owner.services().vfs);
        return (rikka_file_operations::run(vfs, job), None);
    }
    let store = store(owner);
    let operation = rikka_file_operations::run(Arc::clone(&store), job);
    let elevating = Elevating {
        tab: tab.id(),
        at: tab.at().clone(),
        store,
    };
    (operation, Some(elevating))
}

fn launch<B: Browsing>(owner: &mut B, job: Job, elevate: bool) {
    let (operation, elevating) = operate(owner, job);
    if elevate {
        operation.resolve(Resolution::Elevate, true);
    }
    let journal = Journal::Record(operation.kind());
    owner
        .jobs_mut()
        .run(operation, After::Journal(journal, elevating));
}

fn reverse<B: Browsing>(owner: &mut B, direction: Direction) {
    if owner.jobs().showing().is_some() {
        return;
    }
    let Some(reversal) = owner.services().history.borrow_mut().begin(direction) else {
        return;
    };
    let (operation, elevating) = operate(owner, reversal.task());
    let reversing = Reversing::new(owner.services().shared(), reversal, owner.tab().id());
    owner.jobs_mut().run(
        operation,
        After::Journal(Journal::Reverse(reversing), elevating),
    );
}

fn record<B: Browsing>(owner: &B, step: Step) {
    owner.services().history.borrow_mut().record(step);
}

fn created<B: Browsing>(owner: &mut B, at: &Location, folder: bool) {
    record(
        owner,
        match folder {
            true => Step::new_folder(at.clone()),
            false => Step::new_file(at.clone()),
        },
    );
    owner.tab_mut().begin_naming(at, folder);
    refresh_and_select(owner, at.clone());
}

fn refresh_and_select<B: Browsing>(owner: &mut B, at: Location) {
    owner.tab_mut().select_on_arrival(vec![at]);
    owner.refresh();
}

fn elevate<B: Browsing>(owner: &mut B, elevation: Elevation) {
    let vfs = Arc::clone(&owner.services().vfs);
    let id = owner.tab().id();
    let folder = owner.tab().at().clone();
    spawn_blocking(
        move || Elevated {
            landed: elevation.perform(vfs),
            elevation,
            folder,
        },
        move |owner: &mut B, elevated: Elevated| self::elevated(owner, id, elevated),
    );
}

fn elevated<B: Browsing>(owner: &mut B, id: u64, elevated: Elevated) {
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
            owner.fail(wording::failure(&error));
            return;
        }
    };
    let Some(tab) = owner.tab_by_id(id) else {
        return;
    };
    tab.hold_admin(admin, &folder);
    if owner.tab().id() != id {
        return;
    }
    match elevation {
        Elevation::Create { folder, .. } => created(owner, &landed, folder),
        Elevation::Rename { at, .. } => {
            record(owner, Step::renamed(at, landed.clone()));
            refresh_and_select(owner, landed);
        }
    }
}
