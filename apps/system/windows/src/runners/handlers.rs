use rikka_app::prelude::*;
use rikka_dialog::{Chooser, ChooserResponse};
use windows_runner::{Family, Release, Runner, Verification};
use windows_runtime::{Channel, RuntimeId, Status};
use windows_settings::RunnerChoice;

use super::{FAMILIES, InstallJob, Releases, RuntimeJob, Transfer, Update};
use crate::load::Load;
use crate::manager::{Confirm, Manager};
use crate::progress::{throttled, transfer_fraction};
use crate::services::failed;

impl Manager {
    pub(crate) fn open_runners(&mut self) {
        self.reload_runners();
        if self.runners_page.updates.is_none() {
            self.check_updates();
        }
        let family = self.runners_page.family();
        if !self.runners_page.releases.contains_key(&family) {
            self.load_releases(family, 1);
        }
        self.load_runtime_status();
    }

    pub(super) fn open_runners_again(&mut self) {
        self.runners_page.releases.clear();
        self.check_updates();
        self.open_runners();
    }

    fn check_updates(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        self.runners_page.updates = Some(Load::Loading);
        spawn_blocking(
            move || {
                let listing = services.runners.list().map_err(failed)?;
                Ok(services
                    .catalog
                    .updates(&listing.runners)
                    .into_iter()
                    .map(|check| Update {
                        family: check.family,
                        installed: check.installed,
                        update: check.update.map_err(failed),
                    })
                    .collect())
            },
            |manager: &mut Manager, checked: Result<Vec<Update>, String>| {
                manager.runners_page.updates = Some(Load::from_result(checked));
            },
        );
    }

    fn load_releases(&mut self, family: Family, page: u32) {
        let Some(services) = self.services() else {
            return;
        };
        if page == 1 {
            self.runners_page.releases.insert(family, Load::Loading);
        } else {
            self.runners_page.loading_more = true;
        }
        spawn_blocking_keyed(
            ("windows-releases", family),
            move || services.catalog.releases(family, page).map_err(failed),
            move |manager: &mut Manager, listed: Result<windows_runner::ReleasePage, String>| {
                motion::reshape();
                manager.runners_page.loading_more = false;
                let entry = manager
                    .runners_page
                    .releases
                    .entry(family)
                    .or_insert(Load::Loading);
                match (listed, entry) {
                    (Ok(listed), Load::Ready(known)) if page > 1 => {
                        known.releases.extend(listed.releases);
                        known.next = listed.next;
                    }
                    (Ok(listed), entry) => {
                        *entry = Load::Ready(Releases {
                            releases: listed.releases,
                            next: listed.next,
                        });
                    }
                    (Err(error), Load::Ready(_)) => manager.runners_page.error = Some(error),
                    (Err(error), entry) => *entry = Load::Failed(error),
                }
            },
        );
    }

    pub(super) fn set_family(&mut self, at: usize) {
        let Some(family) = FAMILIES.get(at).copied() else {
            return;
        };
        self.runners_page.family = Some(family);
        if !self.runners_page.releases.contains_key(&family) {
            self.load_releases(family, 1);
        }
    }

    pub(super) fn load_more_releases(&mut self) {
        let family = self.runners_page.family();
        let next = self
            .runners_page
            .releases
            .get(&family)
            .and_then(Load::ready)
            .and_then(|releases| releases.next);
        if let Some(next) = next {
            self.load_releases(family, next);
        }
    }

    pub(super) fn request_install(&mut self, release: Release) {
        match release.verification {
            Verification::Unverified => self.ask(Confirm::InstallUnverified(Box::new(release))),
            Verification::ChecksumFile { .. } | Verification::Digest(_) => {
                self.install_runner(release, false)
            }
        }
    }

    pub(crate) fn install_runner(&mut self, release: Release, unverified: bool) {
        if self.runners_page.install.is_some() {
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let cancel = CancelToken::new();
        self.runners_page.error = None;
        self.runners_page.install = Some(InstallJob {
            tag: release.tag.clone(),
            cancel: cancel.clone(),
            fraction: None,
            extracting: false,
        });
        let mut report = throttled(
            self.sender.clone(),
            |transfer: &Transfer| u64::from(transfer.extracting),
            Manager::runner_progress,
        );
        spawn_blocking(
            move || {
                let mut install = services
                    .runners
                    .install(&services.catalog, &release)
                    .cancel_token(cancel)
                    .on_progress(move |progress| {
                        report(match progress {
                            windows_runner::InstallProgress::Downloading(progress) => Transfer {
                                fraction: progress.fraction(),
                                extracting: false,
                            },
                            windows_runner::InstallProgress::Extracting { done, total } => {
                                Transfer {
                                    fraction: transfer_fraction(done, total),
                                    extracting: true,
                                }
                            }
                        });
                    });
                if unverified {
                    install = install.accept_unverified();
                }
                let runner = install.run().map_err(failed)?;
                if let Some(id) =
                    windows_runtime::RuntimeId::required_by(&runner.manifest).map_err(failed)?
                    && services.runtimes.installed(id).map_err(failed)?.is_none()
                {
                    services.runtimes.install(id).run().map_err(failed)?;
                }
                Ok(runner)
            },
            |manager: &mut Manager, installed: Result<Runner, String>| {
                motion::reshape();
                let cancelled = manager
                    .runners_page
                    .install
                    .take()
                    .is_some_and(|job| job.cancel.is_cancelled());
                match installed {
                    Ok(_) => {
                        manager.reload_runners();
                        manager.load_runtime_status();
                        manager.check_updates();
                    }
                    Err(_) if cancelled => {}
                    Err(error) => manager.runners_page.error = Some(error),
                }
            },
        );
    }

    fn runner_progress(&mut self, transfer: Transfer) {
        if let Some(job) = &mut self.runners_page.install {
            job.fraction = transfer.fraction;
            job.extracting = transfer.extracting;
        }
    }

    pub(super) fn cancel_runner_install(&mut self) {
        if let Some(job) = &self.runners_page.install {
            job.cancel.cancel();
        }
    }

    fn pinned_by(&self, name: &str) -> Vec<String> {
        let named = RunnerChoice::Named(name.to_owned());
        let mut users: Vec<String> = self
            .apps
            .ready()
            .map(|apps| {
                apps.iter()
                    .filter(|app| app.settings.runner == named)
                    .map(|app| app.name.clone())
                    .collect()
            })
            .unwrap_or_default();
        if self.preferences.launch.runner == named {
            users.push(tr!("windows.runners.default-setting").to_string());
        }
        users
    }

    pub(super) fn ask_remove_runner(&mut self, name: String) {
        let users = self.pinned_by(&name);
        if !users.is_empty() {
            self.runners_page.error = Some(
                tr!(
                    "windows.runners.pinned",
                    runner = name.as_str(),
                    users = users.join(", ").as_str()
                )
                .to_string(),
            );
            return;
        }
        self.ask(Confirm::RemoveRunner { name });
    }

    pub(crate) fn remove_runner(&mut self, name: String) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.runners.remove(&name).map_err(failed),
            |manager: &mut Manager, removed: Result<(), String>| {
                motion::reshape();
                match removed {
                    Ok(()) => {
                        manager.reload_runners();
                        manager.check_updates();
                    }
                    Err(error) => manager.runners_page.error = Some(error),
                }
            },
        );
    }

    pub(super) fn set_default_runner(&mut self, choice: RunnerChoice) {
        self.save_preferences(move |preferences| preferences.launch.runner = choice);
        self.runners_changed();
    }

    pub(super) fn import_runner(&mut self) {
        let chooser = Chooser::open(tr!("windows.runners.import-title").to_string())
            .parent(window_identifier())
            .directory(true);
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || -> Result<Option<Runner>, String> {
                let ChooserResponse::Files(folders) = chooser.run().map_err(failed)? else {
                    return Ok(None);
                };
                let Some(folder) = folders.into_iter().next() else {
                    return Ok(None);
                };
                services.runners.import(&folder).map(Some).map_err(failed)
            },
            |manager: &mut Manager, imported: Result<Option<Runner>, String>| match imported {
                Ok(Some(_)) => manager.reload_runners(),
                Ok(None) => {}
                Err(error) => manager.runners_page.error = Some(error),
            },
        );
    }

    pub(crate) fn load_runtime_status(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        for id in RuntimeId::all() {
            self.runners_page.runtimes.insert(id, Load::Loading);
            let services = std::sync::Arc::clone(&services);
            spawn_blocking_keyed(
                ("windows-runtime-status", id),
                move || {
                    services
                        .runtimes
                        .status(id, Channel::Stable)
                        .map_err(failed)
                },
                move |manager: &mut Manager, status: Result<Status, String>| {
                    manager
                        .runners_page
                        .runtimes
                        .insert(id, Load::from_result(status));
                },
            );
        }
    }

    pub(super) fn install_runtime(&mut self, id: RuntimeId) {
        if self.runners_page.runtime_job.is_some() {
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let cancel = CancelToken::new();
        self.runners_page.runtime_error = None;
        self.runners_page.runtime_job = Some(RuntimeJob {
            id,
            cancel: cancel.clone(),
            fraction: None,
            extracting: false,
        });
        let mut report = throttled(
            self.sender.clone(),
            |transfer: &Transfer| u64::from(transfer.extracting),
            Manager::runtime_progress,
        );
        spawn_blocking(
            move || {
                services
                    .runtimes
                    .install(id)
                    .cancel_token(cancel)
                    .on_progress(move |progress| {
                        report(match progress {
                            windows_runtime::InstallProgress::Downloading(progress) => Transfer {
                                fraction: progress.fraction(),
                                extracting: false,
                            },
                            windows_runtime::InstallProgress::Extracting { done, total } => {
                                Transfer {
                                    fraction: transfer_fraction(done, total),
                                    extracting: true,
                                }
                            }
                        });
                    })
                    .run()
                    .map(|_| ())
                    .map_err(failed)
            },
            |manager: &mut Manager, installed: Result<(), String>| {
                motion::reshape();
                let cancelled = manager
                    .runners_page
                    .runtime_job
                    .take()
                    .is_some_and(|job| job.cancel.is_cancelled());
                match installed {
                    Ok(()) => manager.load_runtime_status(),
                    Err(_) if cancelled => {}
                    Err(error) => manager.runners_page.runtime_error = Some(error),
                }
            },
        );
    }

    fn runtime_progress(&mut self, transfer: Transfer) {
        if let Some(job) = &mut self.runners_page.runtime_job {
            job.fraction = transfer.fraction;
            job.extracting = transfer.extracting;
        }
    }

    pub(super) fn cancel_runtime_install(&mut self) {
        if let Some(job) = &self.runners_page.runtime_job {
            job.cancel.cancel();
        }
    }

    pub(crate) fn remove_runtime(&mut self, id: RuntimeId) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.runtimes.remove(id).map_err(failed),
            |manager: &mut Manager, removed: Result<(), String>| match removed {
                Ok(()) => manager.load_runtime_status(),
                Err(error) => manager.runners_page.runtime_error = Some(error),
            },
        );
    }
}
