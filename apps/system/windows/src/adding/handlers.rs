use std::path::PathBuf;

use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use windows_library::{App, Candidate, Kind, PrefixPolicy};
use windows_pe::InstallerKind;
use windows_umu_database::Query;

use super::job::{Job, inspect, save_app};
use super::{Adding, Destination, Inspection, Installed, KINDS, MODES, Mode, Stage, Step};
use crate::load::Load;
use crate::manager::{Manager, Page};
use crate::protonfixes::{Picker, Site};
use crate::services::{Outcome, failed};

impl Manager {
    pub(crate) fn begin_adding(&mut self, path: PathBuf) {
        if self.adding.as_ref().is_some_and(Adding::is_working) {
            self.notice = Some(tr!("windows.add.busy").to_string());
            self.go(Page::Adding);
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let destination = match &self.preferences.prefix {
            PrefixPolicy::Own => Destination::NewPrefix,
            PrefixPolicy::Shared { prefix } => Destination::Existing(prefix.clone()),
        };
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.adding = Some(Adding {
            inspection: Load::Loading,
            name: TextDocument::new(&stem),
            kind: Kind::Game,
            mode: Mode::Add,
            destination,
            silent: false,
            protonfixes: Picker::new(&stem),
            protonfixes_id: None,
            suggested: false,
            stage: Stage::Editing,
            error: None,
            path: path.clone(),
        });
        self.go(Page::Adding);
        spawn_blocking(
            move || inspect(&services, &path),
            |manager: &mut Manager, inspected: Outcome<Inspection>| manager.inspected(inspected),
        );
    }

    fn inspected(&mut self, inspected: Outcome<Inspection>) {
        let Some(adding) = &mut self.adding else {
            return;
        };
        if let Ok(inspection) = &inspected {
            let name = inspection
                .shortcut
                .as_ref()
                .map(|(_, candidate)| candidate.name.clone())
                .or_else(|| inspection.product.clone());
            if let Some(name) = name {
                adding.name = TextDocument::new(&name);
                adding.protonfixes = Picker::new(&name);
            }
            let installer = inspection.installer != InstallerKind::Unknown;
            adding.mode =
                match installer && inspection.inside.is_none() && inspection.shortcut.is_none() {
                    true => Mode::Install,
                    false => Mode::Add,
                };
            adding.silent = inspection.installer.silent_install().is_some();
        }
        adding.inspection = Load::from_result(inspected);
        self.suggest_for_adding();
        self.search_protonfixes(Site::Adding);
    }

    pub(crate) fn suggest_for_adding(&mut self) {
        let Some(adding) = &self.adding else {
            return;
        };
        if adding.suggested || adding.inspection.ready().is_none() {
            return;
        }
        let name = adding.name.text().trim().to_owned();
        let executable = adding.file_name();
        let Some(database) = self.umu_database() else {
            return;
        };
        if let Some(adding) = &mut self.adding {
            adding.suggested = true;
        }
        spawn_blocking(
            move || database.best_confident(&Query::new(name).with_executable(executable)),
            |manager: &mut Manager, best: Option<windows_umu_database::Suggestion>| {
                if let (Some(adding), Some(best)) = (&mut manager.adding, best)
                    && adding.protonfixes_id.is_none()
                {
                    adding.protonfixes_id = Some(best.record.umu_id.as_str().to_owned());
                }
            },
        );
    }

    pub(super) fn cancel_adding(&mut self) {
        if let Some(Adding {
            stage: Stage::Working { cancel, .. },
            ..
        }) = &self.adding
        {
            cancel.cancel();
            return;
        }
        self.adding = None;
        self.go(Page::Library);
    }

    pub(super) fn set_adding_kind(&mut self, at: usize) {
        if let Some(adding) = &mut self.adding {
            adding.kind = KINDS.get(at).copied().unwrap_or_default();
        }
    }

    pub(super) fn set_adding_mode(&mut self, at: usize) {
        motion::reshape();
        if let Some(adding) = &mut self.adding {
            adding.mode = MODES.get(at).copied().unwrap_or(Mode::Add);
        }
    }

    pub(super) fn set_destination_new(&mut self, at: usize) {
        motion::reshape();
        let first = self
            .prefix_entries()
            .first()
            .map(|entry| entry.prefix.id().clone());
        if let Some(adding) = &mut self.adding {
            adding.destination = match (at, first) {
                (1, Some(first)) => Destination::Existing(first),
                _ => Destination::NewPrefix,
            };
        }
    }

    pub(super) fn set_destination_existing(&mut self, at: usize) {
        let chosen = self
            .prefix_entries()
            .get(at)
            .map(|entry| entry.prefix.id().clone());
        if let (Some(adding), Some(chosen)) = (&mut self.adding, chosen) {
            adding.destination = Destination::Existing(chosen);
        }
    }

    pub(super) fn set_silent(&mut self, on: bool) {
        if let Some(adding) = &mut self.adding {
            adding.silent = on;
        }
    }

    pub(super) fn adding_step(&mut self, step: Step) {
        if let Some(Adding {
            stage: Stage::Working { step: shown, .. },
            ..
        }) = &mut self.adding
        {
            *shown = step;
        }
    }

    pub(super) fn start_adding(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let preferences = self.preferences.clone();
        let sender = self.sender.clone();
        let Some(adding) = &mut self.adding else {
            return;
        };
        let Some(inspection) = adding.inspection.ready().cloned() else {
            return;
        };
        let name = adding.name.text().trim().to_owned();
        if name.is_empty() {
            adding.error = Some(tr!("windows.details.name-required").to_string());
            return;
        }
        adding.error = None;
        let cancel = CancelToken::new();
        let first = match (
            &inspection.inside,
            &inspection.shortcut,
            &adding.destination,
        ) {
            (Some(_), _, _) | (_, Some(_), _) | (_, _, Destination::Existing(_)) => Step::Preparing,
            (None, None, Destination::NewPrefix) => Step::CreatingPrefix,
        };
        adding.stage = Stage::Working {
            step: first,
            cancel: cancel.clone(),
        };
        let job = Job {
            path: adding.path.clone(),
            name,
            kind: adding.kind,
            destination: match (&inspection.inside, &inspection.shortcut) {
                (Some((prefix, _)), _) | (_, Some((prefix, _))) => {
                    Destination::Existing(prefix.clone())
                }
                (None, None) => adding.destination.clone(),
            },
            silent: adding.silent,
            protonfixes: adding.protonfixes_id.clone(),
            inspection,
            preferences,
            cancel,
            sender,
        };
        match adding.mode {
            Mode::Install => spawn_blocking(
                move || job.install(&services),
                |manager: &mut Manager, installed: Outcome<Installed>| manager.installed(installed),
            ),
            Mode::Add => spawn_blocking(
                move || job.add(&services).map(|app| vec![app]),
                |manager: &mut Manager, added: Outcome<Vec<App>>| manager.added(added),
            ),
        }
    }

    fn installed(&mut self, installed: Outcome<Installed>) {
        motion::reshape();
        self.reload_prefixes();
        let Some(adding) = &mut self.adding else {
            return;
        };
        let cancelled =
            matches!(&adding.stage, Stage::Working { cancel, .. } if cancel.is_cancelled());
        match installed {
            Ok(installed) => {
                adding.stage = Stage::Choosing {
                    prefix: installed.prefix,
                    choices: installed.choices,
                    exit: installed.exit,
                };
            }
            Err(error) => {
                adding.stage = Stage::Editing;
                if !cancelled {
                    adding.error = Some(error);
                }
            }
        }
    }

    fn added(&mut self, added: Outcome<Vec<App>>) {
        motion::reshape();
        self.reload_prefixes();
        match added {
            Ok(apps) => {
                let single = (apps.len() == 1).then(|| apps[0].id.clone());
                for app in apps {
                    self.replace_app(app);
                }
                self.adding = None;
                match single {
                    Some(id) => self.open_details(id),
                    None => self.go(Page::Library),
                }
            }
            Err(error) => {
                if let Some(adding) = &mut self.adding {
                    adding.stage = match std::mem::replace(&mut adding.stage, Stage::Editing) {
                        Stage::Working { .. } | Stage::Editing => Stage::Editing,
                        choosing @ Stage::Choosing { .. } => choosing,
                    };
                    adding.error = Some(error);
                }
            }
        }
    }

    pub(super) fn toggle_choice(&mut self, at: usize, on: bool) {
        if let Some(Adding {
            stage: Stage::Choosing { choices, .. },
            ..
        }) = &mut self.adding
            && let Some(choice) = choices.get_mut(at)
        {
            choice.chosen = on;
        }
    }

    pub(super) fn add_chosen(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let preferences = self.preferences.clone();
        let Some(adding) = &mut self.adding else {
            return;
        };
        let Stage::Choosing {
            prefix, choices, ..
        } = &adding.stage
        else {
            return;
        };
        let prefix = prefix.clone();
        let chosen: Vec<Candidate> = choices
            .iter()
            .filter(|choice| choice.chosen)
            .map(|choice| choice.candidate.clone())
            .collect();
        if chosen.is_empty() {
            return;
        }
        let kind = adding.kind;
        let protonfixes = adding.protonfixes_id.clone();
        adding.error = None;
        spawn_blocking(
            move || {
                chosen
                    .into_iter()
                    .map(|candidate| {
                        let icon = candidate.icon_source.clone();
                        let mut settings = preferences.launch.clone();
                        settings.protonfixes = protonfixes.clone();
                        let mut app = candidate.into_app(prefix.clone(), settings);
                        app.kind = kind;
                        save_app(&services, &preferences, app, icon)
                    })
                    .collect::<Outcome<Vec<App>>>()
            },
            |manager: &mut Manager, added: Outcome<Vec<App>>| manager.added(added),
        );
    }

    pub(super) fn choose_installed_program(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(Adding {
            stage: Stage::Choosing { prefix, .. },
            ..
        }) = &self.adding
        else {
            return;
        };
        let folder = services.prefixes.get(prefix).map(|prefix| prefix.drive_c());
        let mut chooser =
            Chooser::open(tr!("windows.add.choose-title").to_string()).parent(window_identifier());
        if let Ok(folder) = folder {
            chooser = chooser.current_folder(folder);
        }
        spawn_blocking(
            move || chooser.run().map_err(failed),
            |manager: &mut Manager, picked: Result<ChooserResponse, String>| match picked {
                Ok(ChooserResponse::Files(files)) => {
                    if let Some(file) = files.into_iter().next() {
                        manager.adding = None;
                        manager.begin_adding(file);
                    }
                }
                Ok(ChooserResponse::Cancelled) => {}
                Err(error) => {
                    if let Some(adding) = &mut manager.adding {
                        adding.error = Some(error);
                    }
                }
            },
        );
    }
}
