use std::collections::BTreeSet;
use std::rc::Rc;

use rikka_app::prelude::*;
use rikka_ui::hash_of;
use rikka_widgets::{column, row};
use windows_deps::{Catalog, Category, Dependency, Event, Install, Stage};
use windows_prefix::PrefixId;

use crate::format;
use crate::load::{Load, loading};
use crate::manager::Manager;
use crate::progress::{bar, throttled, transfer_fraction};
use crate::services::{failed, tool_label};
use crate::tools::ToolRunner;
use crate::widgets::{failure, labelled};

const CATEGORIES: [Category; 6] = [
    Category::Runtimes,
    Category::DotNet,
    Category::Fonts,
    Category::Media,
    Category::Web,
    Category::Other,
];
const HEADER: u64 = 1 << 40;

#[derive(Clone, Debug, PartialEq)]
struct Plan {
    dependencies: Vec<&'static str>,
    download_size: u64,
}

#[derive(Debug)]
struct Job {
    cancel: CancelToken,
    dependency: Option<&'static str>,
    stage: Option<Stage>,
    finished: usize,
    total: usize,
}

#[derive(Debug)]
pub(crate) struct DepsPanel {
    prefix: PrefixId,
    installed: Load<BTreeSet<String>>,
    chosen: BTreeSet<&'static str>,
    plan: Option<Load<Plan>>,
    job: Option<Job>,
    error: Option<String>,
}

impl DepsPanel {
    pub(crate) fn new(prefix: PrefixId) -> DepsPanel {
        DepsPanel {
            prefix,
            installed: Load::Loading,
            chosen: BTreeSet::new(),
            plan: None,
            job: None,
            error: None,
        }
    }
}

enum Row {
    Header(Category),
    Item(&'static Dependency),
}

impl Manager {
    fn deps(&mut self) -> Option<&mut DepsPanel> {
        self.details.as_mut().map(|details| &mut details.deps)
    }

    pub(crate) fn load_installed_dependencies(&mut self) {
        let (Some(services), Some(prefix)) =
            (self.services(), self.deps().map(|deps| deps.prefix.clone()))
        else {
            return;
        };
        spawn_blocking(
            move || {
                let prefix = services.prefixes.get(&prefix).map_err(failed)?;
                let installed = windows_deps::installed(&prefix).map_err(failed)?;
                Ok(installed.iter().map(|(id, _)| id.to_owned()).collect())
            },
            |manager: &mut Manager, installed: Result<BTreeSet<String>, String>| {
                if let Some(deps) = manager.deps() {
                    deps.installed = Load::from_result(installed);
                }
            },
        );
    }

    fn toggle_dependency(&mut self, id: &'static str, on: bool) {
        let Some(deps) = self.deps() else {
            return;
        };
        if deps.job.is_some() {
            return;
        }
        match on {
            true => deps.chosen.insert(id),
            false => deps.chosen.remove(id),
        };
        self.plan_dependencies();
    }

    fn plan_dependencies(&mut self) {
        motion::reshape();
        let Some(services) = self.services() else {
            return;
        };
        let Some(deps) = self.deps() else {
            return;
        };
        if deps.chosen.is_empty() {
            deps.plan = None;
            return;
        }
        deps.plan = Some(Load::Loading);
        let prefix = deps.prefix.clone();
        let wanted: Vec<&'static str> = deps.chosen.iter().copied().collect();
        spawn_blocking_keyed(
            "windows-dependency-plan",
            move || {
                let prefix = services.prefixes.get(&prefix).map_err(failed)?;
                let plan = Catalog::standard().plan(&prefix, &wanted).map_err(failed)?;
                Ok(Plan {
                    dependencies: plan
                        .dependencies()
                        .iter()
                        .map(|dependency| dependency.id)
                        .collect(),
                    download_size: plan.download_size(),
                })
            },
            |manager: &mut Manager, planned: Result<Plan, String>| {
                if let Some(deps) = manager.deps() {
                    deps.plan = Some(Load::from_result(planned));
                }
            },
        );
    }

    fn install_dependencies(&mut self) {
        let Some(services) = self.services() else {
            return;
        };
        let Some(app) = self
            .details
            .as_ref()
            .and_then(|details| self.app(&details.app))
            .cloned()
        else {
            return;
        };
        let running = self.sessions.is_prefix_running(&app.prefix);
        let Some(deps) = self.deps() else {
            return;
        };
        if deps.job.is_some() {
            return;
        }
        if running {
            deps.error = Some(tr!("windows.dependencies.prefix-running").to_string());
            return;
        }
        let Some(Load::Ready(plan)) = &deps.plan else {
            return;
        };
        let total = plan.dependencies.len();
        let wanted: Vec<&'static str> = deps.chosen.iter().copied().collect();
        let cancel = CancelToken::new();
        deps.error = None;
        deps.job = Some(Job {
            cancel: cancel.clone(),
            dependency: None,
            stage: None,
            finished: 0,
            total,
        });
        let preferences = self.preferences.clone();
        let runner = app.settings.runner.clone();
        let report = throttled(
            self.sender.clone(),
            |event: &Event| hash_of((event.dependency, std::mem::discriminant(&event.stage))),
            Manager::dependency_event,
        );
        spawn_blocking(
            move || {
                let launcher = services.launcher()?;
                let prefix = services.prefixes.get(&app.prefix).map_err(failed)?;
                if launcher.is_running(prefix.id()).map_err(failed)? {
                    return Err(tr!("windows.dependencies.prefix-running").to_string());
                }
                let toolchain = services.toolchain(&runner, &preferences)?;
                let plan = Catalog::standard().plan(&prefix, &wanted).map_err(failed)?;
                let mut tools = ToolRunner::new(
                    launcher,
                    toolchain.setup(&prefix),
                    tool_label("deps", &prefix)?,
                );
                Install::new(&prefix, &services.downloads)
                    .cancel_token(cancel)
                    .on_event(report)
                    .run(&plan, &mut tools)
                    .map_err(failed)
            },
            |manager: &mut Manager, installed: Result<(), String>| {
                motion::reshape();
                let Some(deps) = manager.deps() else {
                    return;
                };
                let cancelled = deps.job.take().is_some_and(|job| job.cancel.is_cancelled());
                match installed {
                    Ok(()) => {
                        deps.chosen.clear();
                        deps.plan = None;
                    }
                    Err(_) if cancelled => {}
                    Err(error) => deps.error = Some(error),
                }
                manager.load_installed_dependencies();
            },
        );
    }

    fn dependency_event(&mut self, event: Event) {
        let Some(job) = self.deps().and_then(|deps| deps.job.as_mut()) else {
            return;
        };
        if event.stage == Stage::Installed {
            job.finished += 1;
        }
        job.dependency = Some(event.dependency);
        job.stage = Some(event.stage);
    }

    fn cancel_dependencies(&mut self) {
        if let Some(job) = self.deps().and_then(|deps| deps.job.as_ref()) {
            job.cancel.cancel();
        }
    }
}

fn category_label(category: Category) -> Label {
    match category {
        Category::Runtimes => tr!("windows.dependencies.runtimes"),
        Category::DotNet => tr!("windows.dependencies.dotnet"),
        Category::Fonts => tr!("windows.dependencies.fonts"),
        Category::Media => tr!("windows.dependencies.media"),
        Category::Web => tr!("windows.dependencies.web"),
        Category::Other => tr!("windows.dependencies.other"),
    }
}

fn dependency_name(id: &str) -> Label {
    Catalog::standard()
        .get(id)
        .map_or_else(|| Label::from(id), |dependency| tr!(dependency.name))
}

fn stage_text(job: &Job) -> Label {
    let name = job
        .dependency
        .map(dependency_name)
        .map(|name| name.to_string())
        .unwrap_or_default();
    match &job.stage {
        None => tr!("windows.dependencies.preparing"),
        Some(Stage::Downloading { file, .. }) => tr!(
            "windows.dependencies.downloading",
            name = name.as_str(),
            file = *file
        ),
        Some(Stage::Verifying { file }) => tr!(
            "windows.dependencies.verifying",
            name = name.as_str(),
            file = *file
        ),
        Some(Stage::Extracting { file, .. }) => tr!(
            "windows.dependencies.extracting",
            name = name.as_str(),
            file = *file
        ),
        Some(Stage::Running { program }) => tr!(
            "windows.dependencies.running",
            name = name.as_str(),
            program = program.to_string().as_str()
        ),
        Some(Stage::Configuring) => tr!("windows.dependencies.configuring", name = name.as_str()),
        Some(Stage::Installed) => tr!("windows.dependencies.installed-step", name = name.as_str()),
    }
}

fn fraction(job: &Job) -> Option<f32> {
    match &job.stage {
        Some(Stage::Downloading { progress, .. }) => progress.fraction(),
        Some(Stage::Extracting { done, total, .. }) => transfer_fraction(*done, *total),
        _ => None,
    }
}

fn rows() -> Vec<Row> {
    let mut rows = Vec::new();
    for category in CATEGORIES {
        let items: Vec<&'static Dependency> = Catalog::standard()
            .dependencies()
            .iter()
            .filter(|dependency| dependency.category == category)
            .collect();
        if items.is_empty() {
            continue;
        }
        rows.push(Row::Header(category));
        rows.extend(items.into_iter().map(Row::Item));
    }
    rows
}

fn item(dependency: &'static Dependency, installed: bool, chosen: bool, busy: bool) -> Element {
    let id = dependency.id;
    container(
        row! {
            checkbox(installed || chosen)
                .enabled(!installed && !busy)
                .on_toggle(move |manager: &mut Manager, on: bool| manager.toggle_dependency(id, on));
            column! {
                text(tr!(dependency.name)).label().no_wrap();
                text(tr!("windows.dependencies.version", version = dependency.version)).caption().muted().no_wrap();
            }
            .gap(Space::HAIR)
            .grow(1.0)
            .min_width(0.0);
            if installed {
                badge(tr!("windows.dependencies.installed")).symbol(MaterialSymbol::CHECK).tint(palette().success);
            }
        }
        .gap(Space::NORMAL)
        .align_items(Align::Center)
        .fill_width(),
    )
    .padding(Inset::xy(Space::NORMAL, Space::SNUG))
    .fill_width()
    .any()
}

pub(crate) fn view(deps: &DepsPanel) -> Element {
    loading(&deps.installed, |installed| {
        let listed: Rc<[Row]> = rows().into();
        let named = Rc::clone(&listed);
        let reachable = Rc::clone(&listed);
        let installed = installed.clone();
        let chosen = deps.chosen.clone();
        let busy = deps.job.is_some();
        let summary = match (&deps.job, &deps.plan) {
            (Some(job), _) => motion::swap(
                "installing",
                column! {
                    bar(fraction(job));
                    row! {
                        text(stage_text(job)).caption().muted().no_wrap().grow(1.0).min_width(0.0);
                        text(tr!("windows.dependencies.count", done = &job.finished.to_string(), total = &job.total.to_string()))
                            .caption()
                            .muted()
                            .odometer(Counting::Value(job.finished as f64));
                        button(text(tr!("windows.action.cancel"))).ghost().small().on_press(Manager::cancel_dependencies);
                    }
                    .gap(Space::SNUG)
                    .align_items(Align::Center)
                    .fill_width();
                }
                .gap(Space::SNUG)
                .fill_width(),
            ),
            (None, None) => motion::swap("idle", text(tr!("windows.dependencies.choose")).caption().muted()),
            (None, Some(Load::Loading)) => motion::swap("planning", spinner().extent(Length::px(16.0))),
            (None, Some(Load::Failed(error))) => motion::swap(("plan-failed", error.clone()), text(error.clone()).caption().color(palette().danger).fill_width()),
            (None, Some(Load::Ready(plan))) => motion::swap(
                "plan",
                row! {
                    text(tr!(
                        "windows.dependencies.plan",
                        count = &plan.dependencies.len().to_string(),
                        size = format::bytes(plan.download_size).as_str()
                    ))
                    .caption()
                    .grow(1.0)
                    .min_width(0.0);
                    button(labelled(MaterialSymbol::DOWNLOAD, tr!("windows.dependencies.install")))
                        .primary()
                        .on_press(Manager::install_dependencies);
                }
                .gap(Space::SNUG)
                .align_items(Align::Center)
                .fill_width(),
            ),
        };
        column! {
            container(summary).surface().radius(Corner::Panel).padding(Space::NORMAL).fill_width();
            failure("dependencies", deps.error.as_deref());
            lazy_column(listed.len(), move |slot| match &listed[slot.index] {
                Row::Header(category) => text(category_label(*category))
                    .caption()
                    .semibold()
                    .muted()
                    .margin(Inset::edges(Space::LOOSE, Space::NORMAL, Space::TIGHT, Space::NORMAL))
                    .any(),
                Row::Item(dependency) => item(
                    dependency,
                    installed.contains(dependency.id),
                    chosen.contains(dependency.id),
                    busy,
                ),
            })
            .named(move |at| match &named[at] {
                Row::Header(category) => HEADER + *category as u64,
                Row::Item(dependency) => hash_of(dependency.id) & (HEADER - 1),
            })
            .reachable(move |at| matches!(reachable[at], Row::Item(_)))
            .grow(1.0)
            .fill_width();
        }
        .gap(Space::NORMAL)
        .fill()
    })
}
