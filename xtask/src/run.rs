use std::ffi::OsString;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use rikka_instance::TAG_ENV;

use crate::builder::{self, BUILD_FOLDER, Profile};
use crate::components::COMPONENTS;
use crate::shipped::{BIN, Component, Contents, Program, SHARED, Shared};
use crate::{host, tree};

const TAG: &str = "dev";

pub(crate) const COMPOSITOR: &str = "rikka-compositor";

pub(crate) const DATA_DIRS_ENV: &str = "XDG_DATA_DIRS";

const DEFAULT_DATA_DIRS: &str = "/usr/local/share:/usr/share";

const SESSION_TREES: &str = "target/session";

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
        Trees::Reached,
        &arguments,
        &environment,
    )
}

pub(crate) fn compositor(workspace: &Path, profile: Profile, arguments: &[String]) -> Result<()> {
    let session: Vec<Contents> = COMPONENTS
        .iter()
        .map(|component| component.session)
        .collect();
    nest(
        workspace,
        profile,
        profile.name(),
        &session,
        Trees::All,
        arguments,
        &[],
    )
}

#[derive(Clone, Copy)]
pub(crate) enum Trees {
    All,
    Reached,
}

fn nest(
    workspace: &Path,
    profile: Profile,
    name: &str,
    session: &[Contents],
    trees: Trees,
    arguments: &[String],
    environment: &[(&str, OsString)],
) -> Result<()> {
    let Some(mode) = display_mode(arguments) else {
        bail!("no Wayland session to nest in; run inside one or pass `-- --headless`");
    };

    let tree = lay(workspace, profile, name, session, trees)?;
    let compositor = tree.join(BIN).join(COMPOSITOR);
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

pub(crate) fn lay(
    workspace: &Path,
    profile: Profile,
    name: &str,
    session: &[Contents],
    trees: Trees,
) -> Result<PathBuf> {
    let tree = workspace.join(SESSION_TREES).join(name);
    let staged = tree.with_extension(STAGED);
    host::reset_dir(&staged)?;
    let programs: Vec<&str> = tree::programs(session).collect();
    let built = builder::build(
        workspace,
        profile,
        None,
        programs.iter().copied(),
        &workspace.join(BUILD_FOLDER).join(name),
    )?;
    let used: Vec<&Shared> = match trees {
        Trees::All => SHARED.iter().collect(),
        Trees::Reached => tree::shared_reached(&built, &programs)?,
    };
    let symbols = tree::Symbols::realise(workspace)?;
    let laid = tree::lay(workspace, &built, &symbols, session, &tree, &staged)?;
    tree::link_shared(&staged, &tree::development_paths(workspace, &used)?)?;
    host::remove(&tree)?;
    std::fs::rename(&staged, &tree)
        .with_context(|| format!("failed to move {} to {}", staged.display(), tree.display()))?;
    println!(
        "laid out session in {} ({} programs, {} data files)",
        tree.display(),
        laid.programs.len(),
        laid.data.len()
    );
    Ok(tree)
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

pub(crate) fn data_dirs(share: &Path) -> Result<OsString> {
    let inherited = std::env::var_os(DATA_DIRS_ENV)
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| DEFAULT_DATA_DIRS.into());
    let dirs: Vec<PathBuf> = std::iter::once(share.to_path_buf())
        .chain(std::env::split_paths(&inherited).filter(|dir| dir != share))
        .collect();
    std::env::join_paths(dirs)
        .with_context(|| format!("failed to add {} to {DATA_DIRS_ENV}", share.display()))
}

pub(crate) fn session_program(named: &str) -> Result<(&'static Component, &'static Program)> {
    let programs = || {
        COMPONENTS.iter().flat_map(|component| {
            let programs = component.session.programs.iter();
            let commands = programs.filter(|program| program.is_command());
            commands.map(move |program| (component, program))
        })
    };
    programs()
        .find(|(_, program)| program.installed == named)
        .with_context(|| {
            let names: Vec<&str> = programs().map(|(_, program)| program.installed).collect();
            format!(
                "unknown program `{named}`; expected one of {}",
                names.join(", ")
            )
        })
}

pub(crate) fn app(
    workspace: &Path,
    named: &str,
    profile: Profile,
    arguments: &[String],
) -> Result<()> {
    let (component, application) = session_program(named)?;
    let programs: Vec<&str> = match component.id == Component::BASE {
        true => vec![application.name],
        false => tree::programs(&[component.session]).collect(),
    };
    let built = builder::build(
        workspace,
        profile,
        None,
        programs.iter().copied(),
        &workspace.join(BUILD_FOLDER).join(profile.name()),
    )?;
    let program = built.program(application.name)?;
    let used = tree::shared_reached(&built, &programs)?;

    println!("\n===== starting {} as {TAG} =====", program.display());
    println!("  app id `{named}-{TAG}`; settings and data are shared with the installed {named}");

    if profile == Profile::Heap {
        println!(
            "  attach a heap profiler after `sudo sysctl kernel.yama.ptrace_scope=0` (set it back \
             to 1 afterwards) with `nix shell --inputs-from . nixpkgs#heaptrack nixpkgs#gdb -c \
             heaptrack --record-only -p {}`",
            std::process::id()
        );
    }

    let mut command = host::clean_command(program);
    command.args(arguments).env(TAG_ENV, TAG);
    for (shared, path) in tree::development_paths(workspace, &used)? {
        command.env(shared.found_by, path);
    }
    host::exec(&mut command)
}
