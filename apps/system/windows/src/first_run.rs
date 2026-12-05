use rikka_app::prelude::*;
use rikka_widgets::{column, row};
use windows_runner::{Family, Runner};
use windows_runtime::RuntimeId;

use crate::manager::Manager;
use crate::progress::{bar, throttled, transfer_fraction};
use crate::services::failed;
use crate::widgets::{failure, labelled};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Step {
    Finding,
    Runner,
    Runtime,
}

#[derive(Debug)]
struct Job {
    cancel: CancelToken,
    step: Step,
    fraction: Option<f32>,
}

#[derive(Debug, Default)]
pub(crate) struct FirstRun {
    job: Option<Job>,
    error: Option<String>,
}

#[derive(Clone, Copy, Debug)]
struct Advance {
    step: Step,
    fraction: Option<f32>,
}

impl Manager {
    pub(crate) fn needs_first_run(&self) -> bool {
        self.runners.ready().is_some_and(Vec::is_empty) || self.first_run.job.is_some()
    }

    fn set_up(&mut self) {
        if self.first_run.job.is_some() {
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let cancel = CancelToken::new();
        self.first_run.error = None;
        self.first_run.job = Some(Job {
            cancel: cancel.clone(),
            step: Step::Finding,
            fraction: None,
        });
        let sender = self.sender.clone();
        spawn_blocking(
            move || -> Result<Runner, String> {
                let release = services
                    .catalog
                    .latest(Family::GeProton)
                    .map_err(failed)?
                    .ok_or_else(|| tr!("windows.setup.no-release").to_string())?;
                let mut report_runner = throttled(
                    sender.clone(),
                    |advance: &Advance| advance.step as u64,
                    Manager::set_up_advanced,
                );
                let runner = services
                    .runners
                    .install(&services.catalog, &release)
                    .cancel_token(cancel.clone())
                    .on_progress(move |progress| {
                        report_runner(Advance {
                            step: Step::Runner,
                            fraction: match progress {
                                windows_runner::InstallProgress::Downloading(progress) => {
                                    progress.fraction()
                                }
                                windows_runner::InstallProgress::Extracting { done, total } => {
                                    transfer_fraction(done, total)
                                }
                            },
                        });
                    })
                    .run()
                    .map_err(failed)?;
                if let Some(id) = RuntimeId::required_by(&runner.manifest).map_err(failed)? {
                    let mut report_runtime = throttled(
                        sender,
                        |advance: &Advance| advance.step as u64,
                        Manager::set_up_advanced,
                    );
                    services
                        .runtimes
                        .install(id)
                        .cancel_token(cancel)
                        .on_progress(move |progress| {
                            report_runtime(Advance {
                                step: Step::Runtime,
                                fraction: match progress {
                                    windows_runtime::InstallProgress::Downloading(progress) => {
                                        progress.fraction()
                                    }
                                    windows_runtime::InstallProgress::Extracting {
                                        done,
                                        total,
                                    } => transfer_fraction(done, total),
                                },
                            });
                        })
                        .run()
                        .map_err(failed)?;
                }
                Ok(runner)
            },
            |manager: &mut Manager, installed: Result<Runner, String>| {
                motion::reshape();
                let cancelled = manager
                    .first_run
                    .job
                    .take()
                    .is_some_and(|job| job.cancel.is_cancelled());
                match installed {
                    Ok(_) => manager.reload_runners(),
                    Err(_) if cancelled => {}
                    Err(error) => manager.first_run.error = Some(error),
                }
            },
        );
    }

    fn set_up_advanced(&mut self, advance: Advance) {
        if let Some(job) = &mut self.first_run.job {
            job.step = advance.step;
            job.fraction = advance.fraction;
        }
    }

    fn cancel_set_up(&mut self) {
        if let Some(job) = &self.first_run.job {
            job.cancel.cancel();
        }
    }
}

pub(crate) fn card(manager: &Manager) -> Element {
    let state = &manager.first_run;
    let action = match &state.job {
        None => motion::swap(
            "idle",
            row! {
                button(labelled(MaterialSymbol::DOWNLOAD, tr!("windows.setup.install")))
                    .primary()
                    .on_press(Manager::set_up);
                text(tr!("windows.setup.recommended")).caption().muted();
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center),
        ),
        Some(job) => motion::swap(
            "running",
            column! {
                bar(job.fraction);
                row! {
                    motion::roll(job.step, text(match job.step {
                        Step::Finding => tr!("windows.setup.finding"),
                        Step::Runner => tr!("windows.setup.runner"),
                        Step::Runtime => tr!("windows.setup.runtime"),
                    }).caption().muted());
                    spacer().grow(1.0);
                    button(text(tr!("windows.action.cancel")))
                        .ghost()
                        .small()
                        .on_press(Manager::cancel_set_up);
                }
                .align_items(Align::Center)
                .fill_width();
            }
            .gap(Space::SNUG)
            .fill_width(),
        ),
    };
    container(
        column! {
            row! {
                icon(MaterialSymbol::ROCKET_LAUNCH).extent(Length::px(28.0)).color(palette().accent);
                column! {
                    text(tr!("windows.setup.title")).heading().semibold();
                    text(tr!("windows.setup.body")).caption().muted().fill_width();
                }
                .gap(Space::HAIR)
                .grow(1.0)
                .min_width(0.0);
            }
            .gap(Space::NORMAL)
            .align_items(Align::Center)
            .fill_width();
            action;
            failure("first-run", state.error.as_deref());
        }
        .gap(Space::ROOMY)
        .fill_width(),
    )
    .surface()
    .radius(Corner::Panel)
    .border(1.0, palette().outline)
    .padding(Space::LOOSE)
    .fill_width()
    .any()
}
