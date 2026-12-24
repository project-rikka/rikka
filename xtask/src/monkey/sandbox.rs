use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Deserialize;

use super::Play;
use crate::builder::Profile;
use crate::components::COMPONENTS;
use crate::run::{self, DATA_DIRS_ENV, Trees};
use crate::shipped::{Component, Contents};
use crate::{host, nix, tree};

const TOOLCHAIN: &str = "RIKKA_TOOLCHAIN";

const LOGS: &str = "target/monkey";

const DESKTOP: &str = "desktop";

const ALWAYS_LAID: [&str; 2] = [Component::BASE, "files"];

const HOME: &str = "/home/monkey";

const RUNTIME_DIR: &str = "/run/monkey";

pub(super) const DOCUMENTS: &str = "/run/documents";

pub(super) const TREE_ENV: &str = "RIKKA_MONKEY_TREE";

pub(super) const LOGS_ENV: &str = "RIKKA_MONKEY_LOGS";

const HIDDEN: [&str; 4] = ["/home", "/run", "/tmp", "/nix/var"];

const GRAPHICS_DEVICES: [&str; 7] = [
    "/dev/dri",
    "/dev/nvidia0",
    "/dev/nvidia-caps",
    "/dev/nvidia-modeset",
    "/dev/nvidia-uvm",
    "/dev/nvidiactl",
    "/dev/udmabuf",
];

const SYSTEM_LINKS: [&str; 2] = ["/run/current-system", "/run/opengl-driver"];

const KEPT_VARIABLES: [&str; 6] = [
    "FONTCONFIG_FILE",
    "LANG",
    "LOCALE_ARCHIVE",
    "PATH",
    "RUST_BACKTRACE",
    "RUST_LOG",
];

#[derive(Deserialize)]
struct Toolchain {
    bwrap: PathBuf,
}

pub(crate) fn sandboxed(
    workspace: &Path,
    profile: Profile,
    program: Option<&str>,
    play: &Play,
    documents: &[PathBuf],
) -> Result<()> {
    let name = program.unwrap_or(DESKTOP);
    let tree = run::lay(
        workspace,
        profile,
        &format!("monkey-{name}"),
        &contents(program)?,
        Trees::Reached,
    )?;
    let logs = workspace.join(LOGS).join(name);
    host::reset_dir(&logs)?;

    let mut command = Command::new(bubblewrap()?);
    command
        .args(["--unshare-all", "--die-with-parent", "--clearenv"])
        .args(["--ro-bind", "/", "/"])
        .args(["--proc", "/proc", "--dev", "/dev"]);
    for folder in HIDDEN {
        command.args(["--tmpfs", folder]);
    }
    for device in GRAPHICS_DEVICES {
        command.args(["--dev-bind-try", device, device]);
    }
    for link in SYSTEM_LINKS {
        command.args(["--ro-bind-try", link, link]);
    }
    command.args(["--perms", "0700", "--dir", RUNTIME_DIR, "--dir", HOME]);
    show(&mut command, workspace, workspace);
    let own = std::env::current_exe().context("failed to find this program")?;
    show(&mut command, &own, &own);
    for document in documents {
        let name = document
            .file_name()
            .with_context(|| format!("{} names no file", document.display()))?;
        show(&mut command, document, &Path::new(DOCUMENTS).join(name));
    }
    command.arg("--bind").arg(&logs).arg(&logs);

    let mut set = |name: &str, value: &OsStr| {
        command.args(["--setenv", name]).arg(value);
    };
    for name in KEPT_VARIABLES {
        if let Some(value) = std::env::var_os(name) {
            set(name, &value);
        }
    }
    set("NO_COLOR", OsStr::new("1"));
    set("HOME", OsStr::new(HOME));
    set("XDG_RUNTIME_DIR", OsStr::new(RUNTIME_DIR));
    set(DATA_DIRS_ENV, &run::data_dirs(&tree.join("share"))?);
    set(TREE_ENV, tree.as_os_str());
    set(LOGS_ENV, logs.as_os_str());

    command
        .arg("--chdir")
        .arg(workspace)
        .arg("--")
        .arg(&own)
        .arg("monkey-session")
        .args(program)
        .arg(format!("--seconds={}", play.seconds))
        .arg(format!("--seed={}", play.seed()));
    host::exec(&mut command)
}

fn contents(program: Option<&str>) -> Result<Vec<Contents>> {
    let component = program.map(run::session_program).transpose()?;
    Ok(COMPONENTS
        .iter()
        .filter(|candidate| {
            component.is_none_or(|(component, _)| {
                ALWAYS_LAID.contains(&candidate.id) || candidate.id == component.id
            })
        })
        .map(|component| component.session)
        .collect())
}

fn bubblewrap() -> Result<PathBuf> {
    let description = std::env::var_os(TOOLCHAIN)
        .with_context(|| format!("{TOOLCHAIN} is not set; run inside `nix develop`"))?;
    let toolchain: Toolchain = host::read_json(Path::new(&description))?;
    let package = toolchain
        .bwrap
        .ancestors()
        .nth(2)
        .context("bubblewrap lies in no package")?;
    nix::realise([package])?;
    Ok(toolchain.bwrap)
}

fn show(command: &mut Command, outside: &Path, inside: &Path) {
    command.arg("--ro-bind").arg(outside).arg(inside);
}

pub(super) fn compositor(tree: &Path) -> PathBuf {
    tree.join(tree::BIN).join(run::COMPOSITOR)
}
