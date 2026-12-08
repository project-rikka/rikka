use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rikka_instance::TAG_ENV;

use crate::bazel::{self, Profile};
use crate::components::COMPONENTS;
use crate::shipped::{
    Component, Contents, DOWNLOADED, Downloaded, Program, Provision, SHARED, Shared,
};
use crate::{host, tree};

const TAG: &str = "dev";

const COMPOSITOR: &str = "rikka-compositor";

const DATA_DIRS_ENV: &str = "XDG_DATA_DIRS";

const DEFAULT_DATA_DIRS: &str = "/usr/local/share:/usr/share";

const SESSION_TREES: &str = ".bazel/session";

const STAGED: &str = "new";

const INSTALLER_DEMO: &[&str] = &["--profile=simple", "--", "rikka-installer", "--demo"];

const INSTALLER_SESSION: &[&str] = &[Component::BASE, "installer"];

const CONFIG_HOME_ENV: &str = "XDG_CONFIG_HOME";

const PRISTINE_SETTINGS: &str = "settings";

pub(crate) fn installer(workspace: &Path, profile: Profile) -> Result<()> {
    let session: Vec<Contents> = COMPONENTS
        .iter()
        .filter(|component| INSTALLER_SESSION.contains(&component.id))
        .map(|component| component.session)
        .collect();
    let programs: Vec<&str> = session
        .iter()
        .flat_map(|contents| contents.programs)
        .map(|program| program.target)
        .collect();
    let used = shared_reached(workspace, &programs)?;
    let arguments: Vec<String> = INSTALLER_DEMO
        .iter()
        .map(|argument| (*argument).to_owned())
        .collect();
    let tree = format!("installer-{}", profile.name());
    let settings = workspace
        .join(SESSION_TREES)
        .join(format!("{tree}-{PRISTINE_SETTINGS}"));
    host::reset_dir(&settings)?;
    let environment = [(CONFIG_HOME_ENV, settings.into_os_string())];
    nest(
        workspace,
        profile,
        &tree,
        &session,
        &used,
        &arguments,
        &environment,
    )
}

pub(crate) fn compositor(workspace: &Path, profile: Profile, arguments: &[String]) -> Result<()> {
    let session: Vec<Contents> = COMPONENTS
        .iter()
        .map(|component| component.session)
        .collect();
    let used: Vec<&Shared> = SHARED.iter().collect();
    nest(
        workspace,
        profile,
        profile.name(),
        &session,
        &used,
        arguments,
        &[],
    )
}

fn nest(
    workspace: &Path,
    profile: Profile,
    name: &str,
    session: &[Contents],
    used: &[&Shared],
    arguments: &[String],
    environment: &[(&str, OsString)],
) -> Result<()> {
    let Some(mode) = display_mode(arguments) else {
        bail!("no Wayland session to nest in; run inside one or pass `-- --headless`");
    };

    let tree = workspace.join(SESSION_TREES).join(name);
    let staged = tree.with_extension(STAGED);
    host::reset_dir(&staged)?;
    let shared = used
        .iter()
        .flat_map(|shared| tree::development_targets(shared));
    let built = bazel::build(workspace, profile, tree::targets(session).chain(shared))?;
    let laid = tree::lay(workspace, &built, session, &tree, &staged)?;
    tree::link_shared(&staged, &built, used)?;
    host::remove(&tree)?;
    std::fs::rename(&staged, &tree)
        .with_context(|| format!("failed to move {} to {}", staged.display(), tree.display()))?;
    println!(
        "laid out session in {} ({} programs, {} data files)",
        tree.display(),
        laid.programs.len(),
        laid.data.len()
    );

    let compositor = tree.join(tree::BIN).join(COMPOSITOR);
    let data = data_dirs(&tree.join("share"))?;
    println!("\n===== starting {} =====", compositor.display());
    if mode == DisplayMode::Window {
        println!("  nested in this session with a private session bus; settings are shared");
    }
    host::exec(
        host::clean_command(&compositor)
            .args(arguments)
            .env(DATA_DIRS_ENV, data)
            .envs(environment.iter().map(|(name, value)| (*name, value))),
    )
}

fn shared_reached(workspace: &Path, targets: &[&str]) -> Result<Vec<&'static Shared>> {
    let mut used = Vec::new();
    for shared in SHARED {
        let needed = match shared.provision {
            Provision::Built { .. } => {
                bazel::depends_on(workspace, targets.iter().copied(), shared.library)?
            }
            Provision::Flake { .. } | Provision::Asset { .. } => true,
        };
        if needed {
            used.push(shared);
        }
    }
    Ok(used)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DisplayMode {
    Window,
    Headless,
}

fn display_mode(arguments: &[String]) -> Option<DisplayMode> {
    let headless = arguments
        .iter()
        .any(|argument| argument == "--headless" || argument.starts_with("--headless="));
    if headless {
        return Some(DisplayMode::Headless);
    }
    let nests = std::env::var_os("WAYLAND_DISPLAY").is_some()
        || std::env::var_os("WAYLAND_SOCKET").is_some();
    nests.then_some(DisplayMode::Window)
}

fn data_dirs(share: &Path) -> Result<OsString> {
    let inherited = std::env::var_os(DATA_DIRS_ENV)
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| DEFAULT_DATA_DIRS.into());
    let dirs: Vec<PathBuf> = std::iter::once(share.to_path_buf())
        .chain(std::env::split_paths(&inherited).filter(|dir| dir != share))
        .collect();
    std::env::join_paths(dirs)
        .with_context(|| format!("failed to add {} to {DATA_DIRS_ENV}", share.display()))
}

pub(crate) fn app(
    workspace: &Path,
    named: &str,
    profile: Profile,
    arguments: &[String],
) -> Result<()> {
    let programs = || {
        COMPONENTS
            .iter()
            .flat_map(|component| component.session.programs)
    };
    let Some(application) = programs().find(|program| program.installed == named) else {
        let names: Vec<&str> = programs()
            .map(|program: &Program| program.installed)
            .collect();
        bail!(
            "unknown program `{named}`; expected one of {}",
            names.join(", ")
        );
    };
    let used = shared_reached(workspace, &[application.target])?;
    let mut downloaded = Vec::new();
    for stand_in in DOWNLOADED {
        if bazel::depends_on(workspace, [application.target], stand_in.library)? {
            downloaded.push(stand_in);
        }
    }
    let shared = used
        .iter()
        .flat_map(|shared| tree::development_targets(shared));
    let built = bazel::build(
        workspace,
        profile,
        [application.target]
            .into_iter()
            .chain(shared)
            .chain(downloaded.iter().map(|stand_in| stand_in.development)),
    )?;
    let program = built.program(application)?;

    println!("\n===== starting {} as {TAG} =====", program.display());
    println!("  app id `{named}-{TAG}`; settings and data are shared with the installed {named}");

    let mut command = host::clean_command(program);
    command.args(arguments).env(TAG_ENV, TAG);
    for shared in used {
        command.env(shared.found_by, tree::development_path(shared, &built)?);
    }
    for stand_in in downloaded {
        command.env(stand_in.found_by, downloaded_folder(stand_in, &built)?);
    }
    host::exec(&mut command)
}

fn downloaded_folder(stand_in: &Downloaded, built: &bazel::BuildOutput) -> Result<PathBuf> {
    built
        .files(stand_in.development)?
        .iter()
        .find(|file| file.file_name().is_some_and(|name| name == stand_in.record))
        .and_then(|record| record.parent())
        .map(Path::to_owned)
        .with_context(|| format!("{} holds no {}", stand_in.development, stand_in.record))
}
