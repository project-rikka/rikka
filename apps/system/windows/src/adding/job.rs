use std::ffi::OsString;
use std::fs::File;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rikka_app::prelude::*;
use windows_launch::{Kind as RunKind, Request};
use windows_library::{App, Candidate, IconSource, Kind, Target};
use windows_pe::{InstallerKind, Launcher as SilentLauncher, Pe};
use windows_prefix::{Prefix, WINDOWS_USER};

use super::{Choice, Destination, Inspection, Installed, Picture, Step};
use crate::manager::Manager;
use crate::services::{Outcome, Services, failed, tool_label};
use crate::tools::run_waiting;

const INSPECT_LIMIT: u64 = 64 * 1024 * 1024;
const SHORTCUT_EXTENSION: &str = "lnk";
const MSIEXEC: &str = "msiexec.exe";
const STAGED_INSTALLERS: &str = "rikka-windows";

pub(super) struct Job {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) kind: Kind,
    pub(super) destination: Destination,
    pub(super) silent: bool,
    pub(super) protonfixes: Option<String>,
    pub(super) inspection: Inspection,
    pub(super) preferences: windows_library::Preferences,
    pub(super) cancel: CancelToken,
    pub(super) sender: Sender<Manager>,
}

impl Job {
    fn step(&self, step: Step) {
        if self
            .sender
            .send(move |manager: &mut Manager| manager.adding_step(step))
            .is_err()
        {
            tracing::debug!("adding progress after the window closed");
        }
    }

    fn prefix(&self, services: &Services) -> Outcome<Prefix> {
        let prefix = match &self.destination {
            Destination::NewPrefix => {
                self.step(Step::CreatingPrefix);
                return services.create_prefix(&self.name, &self.preferences);
            }
            Destination::Existing(id) => services.prefixes.get(id).map_err(failed)?,
        };
        if !prefix.is_initialized() {
            self.step(Step::Preparing);
            services.initialize(&prefix, &self.preferences)?;
        }
        Ok(prefix)
    }

    pub(super) fn install(self, services: &Services) -> Outcome<Installed> {
        let launcher = services.launcher()?;
        let prefix = self.prefix(services)?;
        let before = windows_library::Snapshot::take(&prefix).map_err(failed)?;
        self.step(Step::Installing);
        let toolchain = services.toolchain(&self.preferences.launch.runner, &self.preferences)?;
        let silent = self
            .silent
            .then(|| self.inspection.installer.silent_install())
            .flatten();
        let mut arguments: Vec<OsString> = Vec::new();
        let target = match silent.map(|silent| silent.launcher) {
            Some(SilentLauncher::Msiexec) => {
                let staged = stage_package(&prefix, &self.path)?;
                arguments.extend([OsString::from("/i"), OsString::from(staged)]);
                windows_launch::Target::Prefix {
                    windows_path: MSIEXEC.to_owned(),
                }
            }
            Some(SilentLauncher::Executable) | None
                if self.inspection.installer == InstallerKind::Msi =>
            {
                let staged = stage_package(&prefix, &self.path)?;
                arguments.extend([OsString::from("/i"), OsString::from(staged)]);
                windows_launch::Target::Prefix {
                    windows_path: MSIEXEC.to_owned(),
                }
            }
            Some(SilentLauncher::Executable) | None => windows_launch::Target::Host {
                path: self.path.clone(),
            },
        };
        if let Some(silent) = silent {
            arguments.extend(silent.arguments.iter().map(OsString::from));
        }
        let mut settings = self.preferences.launch.clone();
        settings.gamescope = None;
        settings.mangohud = None;
        let request = Request {
            target,
            arguments,
            working_directory: None,
            kind: RunKind::Program,
            settings,
        };
        let ended = run_waiting(
            launcher,
            &toolchain.setup(&prefix),
            &request,
            &tool_label("install", &prefix)?,
            &self.cancel,
        )?;
        if self.cancel.is_cancelled() {
            return Err(tr!("windows.error.cancelled").to_string());
        }
        self.step(Step::Detecting);
        let after = windows_library::Snapshot::take(&prefix).map_err(failed)?;
        let detection = after.new_since(&before).detect(&prefix);
        let choices = detection
            .candidates
            .into_iter()
            .map(|candidate| Choice {
                icon: candidate.icon_source.as_ref().and_then(render),
                candidate,
                chosen: true,
            })
            .collect();
        Ok(Installed {
            prefix: prefix.id().clone(),
            choices,
            exit: match ended.exit {
                windows_launch::Exit::Code(0) => None,
                windows_launch::Exit::Code(code) => Some(code),
                windows_launch::Exit::Signal(signal) => Some(-signal),
                windows_launch::Exit::Unknown => None,
            },
        })
    }

    pub(super) fn add(self, services: &Services) -> Outcome<App> {
        let prefix = self.prefix(services)?;
        self.step(Step::Saving);
        let mut settings = self.preferences.launch.clone();
        settings.protonfixes = self.protonfixes.clone();
        let (app, icon) = match &self.inspection.shortcut {
            Some((_, candidate)) => {
                let icon = candidate.icon_source.clone();
                let mut app = candidate.clone().into_app(prefix.id().clone(), settings);
                app.name = self.name.clone();
                (app, icon)
            }
            None => {
                let target = match &self.inspection.inside {
                    Some((_, windows_path)) => Target::Prefix {
                        windows_path: windows_path.clone(),
                    },
                    None => Target::Host {
                        path: self.path.clone(),
                    },
                };
                let mut app = self
                    .preferences
                    .new_app(&self.name, prefix.id().clone(), target);
                app.settings = settings;
                (app, Some(IconSource::new(&self.path)))
            }
        };
        let mut app = app;
        app.kind = self.kind;
        save_app(services, &self.preferences, app, icon)
    }
}

pub(super) fn save_app(
    services: &Services,
    preferences: &windows_library::Preferences,
    mut app: App,
    icon: Option<IconSource>,
) -> Outcome<App> {
    if let Some(icon) = &icon {
        app.icon = services.icons.extract(&app.id, icon).map_err(failed)?;
    }
    let app = services.library.add(app).map_err(failed)?;
    if preferences.desktop_entries {
        services
            .entries
            .install(&app, app.icon.as_deref())
            .map_err(failed)?;
    }
    Ok(app)
}

fn stage_package(prefix: &Prefix, path: &Path) -> Outcome<String> {
    let file_name = path
        .file_name()
        .ok_or_else(|| tr!("windows.add.no-file-name").to_string())?;
    let folder = prefix
        .drive_c()
        .join("users")
        .join(WINDOWS_USER)
        .join("Temp")
        .join(STAGED_INSTALLERS);
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let staged = folder.join(file_name);
    std::fs::copy(path, &staged).map_err(failed)?;
    prefix
        .to_windows_path(&staged)
        .ok_or_else(|| tr!("windows.add.no-windows-path").to_string())
}

fn render(source: &IconSource) -> Option<Picture> {
    match source.render() {
        Ok(Some(image)) => {
            let (width, height) = image.dimensions();
            Some(Picture {
                width,
                height,
                pixels: Arc::from(image.into_rgba8()),
            })
        }
        Ok(None) => None,
        Err(error) => {
            tracing::debug!("no icon preview: {error}");
            None
        }
    }
}

pub(super) fn inspect(services: &Services, path: &Path) -> Outcome<Inspection> {
    let is_shortcut = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(SHORTCUT_EXTENSION));
    if is_shortcut {
        let prefix = services
            .prefixes
            .containing(path)
            .ok_or_else(|| tr!("windows.add.shortcut-outside").to_string())?;
        let candidate = Candidate::from_shortcut(&prefix, path).map_err(|rejection| {
            tr!(
                "windows.add.shortcut-rejected",
                reason = &format!("{rejection:?}")
            )
            .to_string()
        })?;
        return Ok(Inspection {
            installer: InstallerKind::Unknown,
            product: Some(candidate.name.clone()),
            icon: candidate.icon_source.as_ref().and_then(render),
            inside: None,
            shortcut: Some((prefix.id().clone(), candidate)),
        });
    }
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(INSPECT_LIMIT).read_to_end(&mut bytes))
        .map_err(|error| format!("{}: {error}", path.display()))?;
    let installer = InstallerKind::detect(&bytes);
    let product = Pe::parse(&bytes)
        .ok()
        .and_then(|pe| pe.resources().ok())
        .and_then(|resources| resources.version_info().ok().flatten())
        .and_then(|info| info.product_name().map(|name| name.trim().to_owned()))
        .filter(|name| !name.is_empty());
    let inside = services.prefixes.containing(path).and_then(|prefix| {
        prefix
            .to_windows_path(path)
            .map(|windows_path| (prefix.id().clone(), windows_path))
    });
    Ok(Inspection {
        installer,
        product,
        icon: render(&IconSource::new(path)),
        inside,
        shortcut: None,
    })
}
