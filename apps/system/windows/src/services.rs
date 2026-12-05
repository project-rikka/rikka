use std::ffi::OsString;

use rikka_app::prelude::*;
use windows_deps::DownloadCache;
use windows_launch::{Host, Kind, Label, Launcher, Request, Setup, Started, Supervisor};
use windows_library::{App, DesktopEntries, Icons, Library, PreferenceStore, Preferences};
use windows_prefix::{Prefix, Prefixes, WindowsSettings};
use windows_runner::{Catalog, Family, Runner, Runners};
use windows_runtime::{InstalledRuntime, RuntimeId, Runtimes};
use windows_settings::RunnerChoice;

pub(crate) type Outcome<T> = Result<T, String>;

pub(crate) fn failed(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[derive(Debug)]
pub(crate) struct Services {
    pub(crate) library: Library,
    pub(crate) preferences: PreferenceStore,
    pub(crate) prefixes: Prefixes,
    pub(crate) runners: Runners,
    pub(crate) runtimes: Runtimes,
    pub(crate) catalog: Catalog,
    pub(crate) icons: Icons,
    pub(crate) entries: DesktopEntries,
    pub(crate) downloads: DownloadCache,
    pub(crate) supervisor: Supervisor,
    launcher: Outcome<Launcher>,
}

pub(crate) struct Toolchain {
    pub(crate) runner: Runner,
    pub(crate) runtime: InstalledRuntime,
}

impl Toolchain {
    pub(crate) fn setup<'a>(&'a self, prefix: &'a Prefix) -> Setup<'a> {
        Setup {
            runner: &self.runner,
            runtime: &self.runtime,
            prefix,
        }
    }
}

impl Services {
    pub(crate) fn open() -> Outcome<Services> {
        let supervisor = Supervisor::open().map_err(failed)?;
        let launcher = Host::locate()
            .map(|host| Launcher::new(host, supervisor.clone()))
            .map_err(failed);
        Ok(Services {
            library: Library::open().map_err(failed)?,
            preferences: PreferenceStore::open().map_err(failed)?,
            prefixes: Prefixes::open().map_err(failed)?,
            runners: Runners::open().map_err(failed)?,
            runtimes: Runtimes::open().map_err(failed)?,
            catalog: Catalog::new(),
            icons: Icons::open().map_err(failed)?,
            entries: DesktopEntries::open().map_err(failed)?,
            downloads: DownloadCache::open().map_err(failed)?,
            supervisor,
            launcher,
        })
    }

    pub(crate) fn launcher(&self) -> Outcome<&Launcher> {
        self.launcher.as_ref().map_err(Clone::clone)
    }

    pub(crate) fn toolchain(
        &self,
        choice: &RunnerChoice,
        preferences: &Preferences,
    ) -> Outcome<Toolchain> {
        let listing = self.runners.list().map_err(failed)?;
        let runner = pick_runner(choice, &preferences.launch.runner, &listing.runners)?.clone();
        let id = RuntimeId::required_by(&runner.manifest)
            .map_err(failed)?
            .ok_or_else(|| {
                tr!(
                    "windows.error.no-runtime",
                    runner = runner.display_name.as_str()
                )
                .to_string()
            })?;
        let runtime = self
            .runtimes
            .installed(id)
            .map_err(failed)?
            .ok_or_else(|| {
                tr!("windows.error.runtime-missing", runtime = id.title()).to_string()
            })?;
        Ok(Toolchain { runner, runtime })
    }

    pub(crate) fn launch(&self, app: &App, preferences: &Preferences) -> Outcome<Started> {
        let launcher = self.launcher()?;
        let prefix = self.prefixes.get(&app.prefix).map_err(failed)?;
        let toolchain = self.toolchain(&app.settings.runner, preferences)?;
        let request = Request {
            target: launch_target(&app.target),
            arguments: app.arguments.iter().map(OsString::from).collect(),
            working_directory: app.working_directory.clone(),
            kind: Kind::Program,
            settings: app.settings.clone(),
        };
        let label = Label::new(app.id.as_str()).map_err(failed)?;
        launcher
            .launch(&toolchain.setup(&prefix), &request, &label)
            .map_err(failed)
    }

    pub(crate) fn create_prefix(&self, name: &str, preferences: &Preferences) -> Outcome<Prefix> {
        self.launcher()?;
        self.toolchain(&RunnerChoice::Default, preferences)?;
        let prefix = self.prefixes.create(name).map_err(failed)?.prefix;
        if let Err(error) = self.initialize(&prefix, preferences) {
            if let Err(cleanup) = self.prefixes.delete(prefix.id()) {
                tracing::warn!(prefix = %prefix.id(), "failed to remove the unprepared prefix: {cleanup}");
            }
            return Err(error);
        }
        Ok(prefix)
    }

    pub(crate) fn initialize(&self, prefix: &Prefix, preferences: &Preferences) -> Outcome<()> {
        let launcher = self.launcher()?;
        let toolchain = self.toolchain(&RunnerChoice::Default, preferences)?;
        let label = tool_label("setup", prefix)?;
        launcher
            .initialize(
                &toolchain.setup(prefix),
                &WindowsSettings::default(),
                &label,
            )
            .map_err(failed)?;
        prefix.set_runner(&toolchain.runner.name).map_err(failed)
    }
}

pub(crate) fn open_path(path: &std::path::Path) -> Outcome<()> {
    rikka_open::open(&path.display().to_string()).map_err(failed)
}

pub(crate) fn tool_label(purpose: &str, prefix: &Prefix) -> Outcome<Label> {
    Label::new(format!("{purpose}-{}", prefix.id())).map_err(failed)
}

pub(crate) fn launch_target(target: &windows_library::Target) -> windows_launch::Target {
    match target {
        windows_library::Target::Prefix { windows_path } => windows_launch::Target::Prefix {
            windows_path: windows_path.clone(),
        },
        windows_library::Target::Host { path } => {
            windows_launch::Target::Host { path: path.clone() }
        }
    }
}

pub(crate) fn pick_runner<'a>(
    choice: &RunnerChoice,
    default: &RunnerChoice,
    runners: &'a [Runner],
) -> Outcome<&'a Runner> {
    let named = match (choice, default) {
        (RunnerChoice::Named(name), _) | (RunnerChoice::Default, RunnerChoice::Named(name)) => {
            Some(name)
        }
        (RunnerChoice::Default, RunnerChoice::Default) => None,
    };
    match named {
        Some(name) => runners
            .iter()
            .find(|runner| &runner.name == name)
            .ok_or_else(|| tr!("windows.error.runner-missing", runner = name.as_str()).to_string()),
        None => runners
            .iter()
            .max_by_key(|runner| {
                let identity = runner.identity.as_ref();
                (
                    identity.is_some_and(|identity| identity.family == Family::GeProton),
                    identity.map(|identity| identity.version.clone()),
                )
            })
            .ok_or_else(|| tr!("windows.error.no-runner").to_string()),
    }
}
