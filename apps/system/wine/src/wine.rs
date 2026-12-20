use std::collections::HashSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rikka_app::prelude::*;
use rikka_net::CancelToken;
use rikka_sync::Mutex;
use rikka_ui::Element;
use rikka_watch::{Reach, Watcher};
use rikka_widgets::{column, row};
use wine_bottles::Bottle;
use wine_install::{Progress, Stage};
use wine_launch::{Host, Purpose, RunRecord};
use wine_runners::{Release, Requirement, Runner, Source};
use wine_runtime::{InstalledRuntime, RuntimeId};

use crate::bottle::{self, BottlePage};
use crate::library::{self, Creating};
use crate::load::Load;
use crate::opening::{self, Opening};
use crate::run::{self, Invocation};
use crate::runners;
use crate::services::Services;
use crate::sidebar;
use crate::system;

pub(crate) const STAGE: &str = "wine-stage";
const DIALOG: f32 = 440.0;
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
pub(crate) const STOP_GRACE: Duration = Duration::from_secs(8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Page {
    Bottles,
    Bottle,
    Runners,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) message: String,
    pub(crate) failed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Confirm {
    DeleteBottle(String),
    RemoveRunner(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum JobKey {
    Runner(String),
    Runtime(RuntimeId),
}

pub(crate) struct Job {
    pub(crate) key: JobKey,
    pub(crate) progress: Option<Progress>,
    cancel: CancelToken,
}

#[derive(State)]
pub(crate) struct Wine {
    #[untracked]
    pub(crate) sender: Sender<Wine>,
    #[untracked]
    watcher: Option<Watcher>,
    pub(crate) services: Option<Arc<Services>>,
    pub(crate) fatal: Option<String>,
    pub(crate) host: Option<Host>,
    pub(crate) page: Page,
    pub(crate) bottles: Vec<Bottle>,
    pub(crate) selected: Option<String>,
    pub(crate) bottle: BottlePage,
    pub(crate) runners: Vec<Runner>,
    pub(crate) runtimes: Vec<InstalledRuntime>,
    pub(crate) releases: Vec<(Source, Load<Vec<Release>>)>,
    pub(crate) jobs: Vec<Job>,
    pub(crate) runs: Vec<RunRecord>,
    pub(crate) creating: Option<Creating>,
    pub(crate) opening: Option<Opening>,
    pub(crate) confirm: Option<Confirm>,
    pub(crate) notice: Option<Notice>,
}

impl std::fmt::Debug for Wine {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Wine")
            .field("page", &self.page)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl Wine {
    pub(crate) fn new(sender: Sender<Wine>) -> Wine {
        let (services, fatal) = match Services::open() {
            Ok(services) => (Some(Arc::new(services)), None),
            Err(error) => (None, Some(error)),
        };
        Wine {
            sender,
            watcher: None,
            services,
            fatal,
            host: None,
            page: Page::Bottles,
            bottles: Vec::new(),
            selected: None,
            bottle: BottlePage::default(),
            runners: Vec::new(),
            runtimes: Vec::new(),
            releases: Source::ALL
                .into_iter()
                .map(|source| (source, Load::Idle))
                .collect(),
            jobs: Vec::new(),
            runs: Vec::new(),
            creating: None,
            opening: None,
            confirm: None,
            notice: None,
        }
    }

    pub(crate) fn start(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(Host::probe, |wine: &mut Wine, host: Host| {
            wine.host = Some(host)
        });
        self.reload_bottles();
        self.reload_runners();
        self.watch_runs(&services);
        self.reload_runs();
    }

    pub(crate) fn opened_with(&mut self, request: LaunchRequest) {
        if let Some(path) = request.paths().into_iter().next() {
            self.begin_opening(path);
        }
    }

    pub(crate) fn services(&self) -> Option<Arc<Services>> {
        self.services.clone()
    }

    pub(crate) fn go(&mut self, page: Page) {
        self.page = page;
        if page == Page::Runners {
            self.load_releases(false);
        }
    }

    pub(crate) fn tell(&mut self, message: impl Into<Label>) {
        self.notice = Some(Notice {
            message: message.into().to_string(),
            failed: false,
        });
    }

    pub(crate) fn fail(&mut self, message: impl Into<Label>) {
        self.notice = Some(Notice {
            message: message.into().to_string(),
            failed: true,
        });
    }

    fn dismiss(&mut self) {
        self.notice = None;
    }

    pub(crate) fn ask(&mut self, confirm: Confirm) {
        self.confirm = Some(confirm);
    }

    fn cancel_confirm(&mut self) {
        self.confirm = None;
    }

    fn accept_confirm(&mut self) {
        match self.confirm.take() {
            Some(Confirm::DeleteBottle(id)) => self.delete_bottle(&id),
            Some(Confirm::RemoveRunner(name)) => self.remove_runner(&name),
            None => {}
        }
    }

    pub(crate) fn bottle(&self, id: &str) -> Option<&Bottle> {
        self.bottles.iter().find(|bottle| bottle.id == id)
    }

    pub(crate) fn runner(&self, name: &str) -> Option<&Runner> {
        self.runners.iter().find(|runner| runner.name == name)
    }

    pub(crate) fn recommended_release(&self) -> Option<&Release> {
        self.releases
            .iter()
            .find(|(source, _)| *source == Source::GeProton)
            .and_then(|(_, load)| load.ready()?.first())
    }

    pub(crate) fn usable_runners(&self) -> Vec<&Runner> {
        self.runners
            .iter()
            .filter(|runner| !matches!(runner.requirement, Requirement::Unsupported(_)))
            .collect()
    }

    pub(crate) fn replace_bottle(&mut self, bottle: Bottle) {
        match self.bottles.iter_mut().find(|known| known.id == bottle.id) {
            Some(known) => *known = bottle,
            None => self.bottles.push(bottle),
        }
        wine_bottles::sort_by_name(&mut self.bottles);
    }

    pub(crate) fn refresh_bottle(&mut self, bottle: Bottle) {
        let selected = self.selected.as_deref() == Some(bottle.id.as_str());
        self.replace_bottle(bottle);
        if selected {
            self.load_bottle_files();
        }
    }

    pub(crate) fn reload_bottles(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || services.bottles.list(),
            |wine: &mut Wine, listing: wine_bottles::Listing| {
                wine.bottles = listing.bottles;
                if let Some(problem) = listing.problems.first() {
                    wine.fail(problem.to_string());
                }
                if wine
                    .selected
                    .as_deref()
                    .is_some_and(|id| wine.bottle(id).is_none())
                {
                    wine.selected = None;
                    wine.page = Page::Bottles;
                }
            },
        );
    }

    pub(crate) fn reload_bottle(&mut self, id: &str) {
        let Some(services) = self.services() else {
            return;
        };
        let id = id.to_owned();
        spawn_blocking(
            move || services.bottles.get(&id),
            |wine: &mut Wine, loaded: wine_bottles::Result<Bottle>| match loaded {
                Ok(bottle) => wine.refresh_bottle(bottle),
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }

    pub(crate) fn edit_bottle(
        &mut self,
        id: &str,
        change: impl FnOnce(&mut wine_bottles::BottleConfig) + Send + 'static,
    ) {
        let Some(services) = self.services() else {
            return;
        };
        let id = id.to_owned();
        spawn_blocking(
            move || services.bottles.update(&id, change),
            |wine: &mut Wine, updated: wine_bottles::Result<Bottle>| match updated {
                Ok(bottle) => wine.replace_bottle(bottle),
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }

    pub(crate) fn reload_runners(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking(
            move || {
                let runners = services.runners.list();
                let runtimes = RuntimeId::ALL
                    .into_iter()
                    .filter_map(|id| services.runtimes.installed(id))
                    .collect::<Vec<_>>();
                (runners, runtimes)
            },
            |wine: &mut Wine, (runners, runtimes): (Vec<Runner>, Vec<InstalledRuntime>)| {
                wine.runners = runners;
                wine.runtimes = runtimes;
            },
        );
    }

    fn watch_runs(&mut self, services: &Services) {
        let folder = services.runs.folder().to_path_buf();
        if let Err(error) = std::fs::create_dir_all(&folder) {
            tracing::warn!("failed to create {}: {error}", folder.display());
            return;
        }
        let sender = self.sender.clone();
        let watcher = Watcher::spawn(move |_| {
            if sender.send(Wine::reload_runs).is_err() {
                tracing::debug!("a run changed after the window closed");
            }
        });
        match watcher {
            Ok(watcher) => {
                if let Err(error) = watcher.watch(&folder, Reach::Contents) {
                    tracing::warn!("failed to watch running programs: {error}");
                }
                self.watcher = Some(watcher);
            }
            Err(error) => tracing::warn!("failed to start the run watcher: {error}"),
        }
    }

    pub(crate) fn reload_runs(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        spawn_blocking_keyed(
            "wine-runs",
            move || services.runs.list(),
            |wine: &mut Wine, runs: Vec<RunRecord>| {
                let before: HashSet<String> =
                    wine.runs.iter().map(|run| run.bottle.clone()).collect();
                let after: HashSet<String> = runs.iter().map(|run| run.bottle.clone()).collect();
                wine.runs = runs;
                for ended in before.difference(&after) {
                    wine.reload_bottle(ended);
                    if wine.selected.as_deref() == Some(ended.as_str()) {
                        wine.bottle_ended();
                    }
                }
            },
        );
    }

    pub(crate) fn runs_of(&self, bottle: &str) -> Vec<&RunRecord> {
        self.runs
            .iter()
            .filter(|run| run.bottle == bottle)
            .collect()
    }

    pub(crate) fn program_run(&self, bottle: &str, program: &str) -> Option<&RunRecord> {
        self.runs
            .iter()
            .find(|run| run.bottle == bottle && run.purpose == Purpose::Program(program.to_owned()))
    }

    pub(crate) fn launch(&mut self, bottle_id: &str, invocation: Invocation) -> bool {
        let Some(bottle) = self.bottle(bottle_id) else {
            return false;
        };
        let Some(runner) = self.runner(&bottle.config.runner).cloned() else {
            self.fail(tr!(
                "wine.run.no-runner",
                runner = bottle.config.runner.as_str()
            ));
            return false;
        };
        match &runner.requirement {
            Requirement::Unsupported(_) => {
                self.fail(tr!(
                    "wine.run.unsupported",
                    runner = runner.display_name.as_str()
                ));
                return false;
            }
            Requirement::Runtime(id) if !self.runtimes.iter().any(|runtime| runtime.id == *id) => {
                self.install_runtime(*id, Some((bottle_id.to_owned(), invocation)));
                return false;
            }
            Requirement::Runtime(_) | Requirement::Host => {}
        }
        match run::start(bottle_id, &invocation) {
            Ok(_) => true,
            Err(error) => {
                self.fail(tr!("wine.run.failed", reason = error.as_str()));
                false
            }
        }
    }

    pub(crate) fn stop_runs(&mut self, records: Vec<RunRecord>) {
        spawn_blocking(
            move || {
                for record in &records {
                    wine_launch::stop(record, STOP_GRACE);
                }
            },
            |wine: &mut Wine, ()| wine.reload_runs(),
        );
    }

    pub(crate) fn job(&self, key: &JobKey) -> Option<&Job> {
        self.jobs.iter().find(|job| job.key == *key)
    }

    pub(crate) fn cancel_job(&mut self, key: &JobKey) {
        if let Some(job) = self.job(key) {
            job.cancel.cancel();
        }
    }

    fn begin_job(
        &mut self,
        key: JobKey,
    ) -> Option<(CancelToken, impl Fn(Progress) + Send + Sync + 'static)> {
        if self.job(&key).is_some() {
            return None;
        }
        let cancel = CancelToken::new();
        self.jobs.push(Job {
            key: key.clone(),
            progress: None,
            cancel: cancel.clone(),
        });
        let sender = self.sender.clone();
        let last: Mutex<Option<(Instant, Stage)>> = Mutex::new(None);
        let report = move |progress: Progress| {
            let now = Instant::now();
            let mut last = last.lock();
            let finished = progress.fraction.is_some_and(|fraction| fraction >= 1.0);
            let due = match *last {
                Some((at, stage)) => {
                    stage != progress.stage
                        || finished
                        || now.duration_since(at) >= PROGRESS_INTERVAL
                }
                None => true,
            };
            if !due {
                return;
            }
            *last = Some((now, progress.stage));
            let key = key.clone();
            let _ = sender.send(move |wine: &mut Wine| {
                if let Some(job) = wine.jobs.iter_mut().find(|job| job.key == key) {
                    job.progress = Some(progress);
                }
            });
        };
        Some((cancel, report))
    }

    fn end_job(&mut self, key: &JobKey) {
        self.jobs.retain(|job| job.key != *key);
    }

    pub(crate) fn install_runtime(&mut self, id: RuntimeId, then: Option<(String, Invocation)>) {
        let Some(services) = self.services() else {
            return;
        };
        let key = JobKey::Runtime(id);
        let Some((cancel, report)) = self.begin_job(key.clone()) else {
            return;
        };
        spawn(
            async move {
                let version = services.runtimes.latest(id).await?;
                if let Some(current) = services
                    .runtimes
                    .installed(id)
                    .filter(|runtime| runtime.version.as_deref() == Some(version.as_str()))
                {
                    return Ok((current, false));
                }
                services
                    .runtimes
                    .install(id, &version, cancel, report)
                    .await
                    .map(|runtime| (runtime, true))
            },
            move |wine: &mut Wine, installed: wine_runtime::Result<(InstalledRuntime, bool)>| {
                wine.end_job(&key);
                match installed {
                    Ok((runtime, fresh)) => {
                        if !fresh && then.is_none() {
                            wine.tell(tr!("wine.runners.runtime-current", runtime = id.label()));
                        }
                        wine.runtimes.retain(|known| known.id != runtime.id);
                        wine.runtimes.push(runtime);
                        if let Some((bottle, invocation)) = then.clone() {
                            wine.launch(&bottle, invocation);
                        }
                    }
                    Err(wine_runtime::Error::Install(wine_install::Error::Cancelled)) => {}
                    Err(error) => wine.fail(error.to_string()),
                }
            },
        );
    }

    pub(crate) fn install_runner(&mut self, release: Release, for_creation: bool) {
        let Some(services) = self.services() else {
            return;
        };
        let key = JobKey::Runner(release.tag.clone());
        let Some((cancel, report)) = self.begin_job(key.clone()) else {
            return;
        };
        spawn(
            async move { services.runners.install(&release, cancel, report).await },
            move |wine: &mut Wine, installed: wine_runners::Result<Runner>| {
                wine.end_job(&key);
                match installed {
                    Ok(runner) => {
                        wine.tell(tr!(
                            "wine.runners.installed",
                            runner = runner.display_name.as_str()
                        ));
                        if let Some(creating) = &mut wine.creating
                            && for_creation
                        {
                            creating.runner = Some(runner.name.clone());
                        }
                        wine.reload_runners();
                    }
                    Err(wine_runners::Error::Install(wine_install::Error::Cancelled)) => {}
                    Err(error) => wine.fail(error.to_string()),
                }
            },
        );
    }

    pub(crate) fn load_releases(&mut self, again: bool) {
        let Some(services) = self.services() else {
            return;
        };
        for (source, load) in &mut self.releases {
            if !again && matches!(load, Load::Ready(_) | Load::Loading) {
                continue;
            }
            *load = Load::Loading;
            let source = *source;
            let services = Arc::clone(&services);
            spawn_keyed(
                ("wine-releases", source.name()),
                async move { services.releases.list(source).await },
                move |wine: &mut Wine, listed: wine_runners::Result<Vec<Release>>| {
                    if let Some((_, load)) =
                        wine.releases.iter_mut().find(|(known, _)| *known == source)
                    {
                        *load = match listed {
                            Ok(releases) => Load::Ready(releases),
                            Err(error) => Load::Failed(error.to_string()),
                        };
                    }
                },
            );
        }
    }

    fn remove_runner(&mut self, name: &str) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(runner) = self.runner(name).cloned() else {
            return;
        };
        spawn_blocking(
            move || services.runners.remove(&runner),
            |wine: &mut Wine, removed: wine_runners::Result<()>| {
                if let Err(error) = removed {
                    wine.fail(error.to_string());
                }
                wine.reload_runners();
            },
        );
    }

    fn delete_bottle(&mut self, id: &str) {
        if !self.runs_of(id).is_empty() {
            self.fail(tr!("wine.bottle.delete-running"));
            return;
        }
        let Some(services) = self.services() else {
            return;
        };
        let id = id.to_owned();
        spawn_blocking(
            move || {
                services.entries.remove_bottle(&id)?;
                services.bottles.delete(&id).map(|()| id)
            },
            |wine: &mut Wine, deleted: wine_bottles::Result<String>| match deleted {
                Ok(id) => {
                    wine.bottles.retain(|bottle| bottle.id != id);
                    if wine.selected.as_deref() == Some(id.as_str()) {
                        wine.selected = None;
                        wine.go(Page::Bottles);
                    }
                }
                Err(error) => wine.fail(error.to_string()),
            },
        );
    }
}

pub(crate) fn view(wine: &Wine) -> impl View {
    if let Some(fatal) = &wine.fatal {
        return status_page(
            MaterialSymbol::ERROR,
            tr!("wine.fatal", reason = fatal.as_str()),
        )
        .tint(palette().danger)
        .fill()
        .any();
    }
    let body = column! {
        notice(wine);
        page(wine).grow(1.0).fill_width();
    }
    .fill();
    let mut layers = vec![
        row! {
            sidebar::view(wine);
            rule_upright();
            body.grow(1.0).fill_height();
        }
        .fill()
        .build()
        .keyed(STAGE),
    ];
    layers.extend(library::creating_sheet(wine));
    layers.extend(opening::sheet(wine));
    layers.extend(bottle::sheets(wine));
    layers.extend(confirm_sheet(wine));
    column_of(layers).fill().any()
}

fn page(wine: &Wine) -> Element {
    let content = match wine.page {
        Page::Bottles => library::view(wine),
        Page::Bottle => bottle::view(wine),
        Page::Runners => runners::view(wine),
        Page::System => system::view(wine),
    };
    page_stack(wine.page as usize, content).fill().any()
}

fn notice(wine: &Wine) -> Collapsible {
    let shown = wine.notice.as_ref().map(|notice| {
        let (symbol, tint) = match notice.failed {
            true => (MaterialSymbol::ERROR, palette().danger),
            false => (MaterialSymbol::CHECK_CIRCLE, palette().success),
        };
        container(motion::swap(
            (notice.failed, notice.message.clone()),
            banner(notice.message.clone())
                .symbol(symbol)
                .tint(tint)
                .on_dismiss(tr!("wine.action.dismiss"), Wine::dismiss),
        ))
        .padding(Inset::xy(Space::LOOSE, Space::SNUG))
        .fill_width()
    });
    collapsible(shown).fill_width()
}

fn confirm_sheet(wine: &Wine) -> Vec<Element> {
    let Some(confirm) = &wine.confirm else {
        return Vec::new();
    };
    let (heading, body, action) = match confirm {
        Confirm::DeleteBottle(id) => (
            tr!("wine.confirm.delete-bottle"),
            tr!(
                "wine.confirm.delete-bottle-body",
                name = wine
                    .bottle(id)
                    .map_or(id.as_str(), |bottle| bottle.config.name.as_str())
            ),
            tr!("wine.action.delete"),
        ),
        Confirm::RemoveRunner(name) => (
            tr!("wine.confirm.remove-runner"),
            tr!("wine.confirm.remove-runner-body", name = name.as_str()),
            tr!("wine.action.remove"),
        ),
    };
    sheet(
        column! {
            text(heading).label().semibold();
            text(body).label().muted().fill_width();
            row! {
                spacer().grow(1.0);
                button(text(tr!("wine.action.cancel"))).ghost().on_press(Wine::cancel_confirm);
                button(text(action)).danger().on_press(Wine::accept_confirm);
            }
            .gap(Space::SNUG)
            .align_items(Align::Center)
            .fill_width();
        }
        .gap(Space::ROOMY)
        .padding(20.0)
        .fill_width(),
    )
    .width(DIALOG)
    .on_dismiss(Wine::cancel_confirm)
    .keyed("wine-confirm")
    .centered_on(STAGE)
    .with_scrim()
}
