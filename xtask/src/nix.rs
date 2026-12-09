use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::host;

const SHIPPED: &str = "bazel.shipped";

const SHIPPED_PREFIX: &str = "-rikka-shipped-";

const LOCK: &str = "flake.lock";

const ROOT: &str = "root";

const NIXPKGS: &str = "nixpkgs";

const NIXPKGS_REPOSITORY: &str = "github:NixOS/nixpkgs";

#[derive(Deserialize)]
struct Lock {
    nodes: BTreeMap<String, LockNode>,
}

#[derive(Deserialize)]
struct LockNode {
    #[serde(default)]
    inputs: BTreeMap<String, serde_json::Value>,
    locked: Option<Locked>,
}

#[derive(Deserialize)]
struct Locked {
    rev: Option<String>,
}

pub(crate) fn command() -> Result<Command> {
    let mut command = host::clean_command(&host::require("nix")?);
    command.args(["--extra-experimental-features", "nix-command flakes"]);
    Ok(command)
}

/// Substitutes or builds store paths, for commands that read them from this machine's store.
pub(crate) fn realise<'p>(paths: impl IntoIterator<Item = &'p Path>) -> Result<()> {
    host::run(command()?.args(["build", "--no-link"]).args(paths))
}

/// Locks the flake's `input` at the revision its `nixpkgs` input is locked at, so that input moves
/// only when this is called again.
pub(crate) fn lock_at_nixpkgs(workspace: &Path, input: &str) -> Result<()> {
    let path = workspace.join(LOCK);
    let lock: Lock = serde_json::from_str(&host::read(&path)?)
        .with_context(|| format!("failed to parse {}", path.display()))?;
    let node = lock
        .nodes
        .get(ROOT)
        .and_then(|root| root.inputs.get(NIXPKGS))
        .and_then(serde_json::Value::as_str)
        .with_context(|| format!("{} has no {NIXPKGS} input", path.display()))?;
    let revision = lock
        .nodes
        .get(node)
        .and_then(|node| node.locked.as_ref())
        .and_then(|locked| locked.rev.as_deref())
        .with_context(|| format!("{} locks {NIXPKGS} at no revision", path.display()))?;
    host::run(
        command()?
            .current_dir(workspace)
            .args(["flake", "lock", "--override-input", input])
            .arg(format!("{NIXPKGS_REPOSITORY}/{revision}")),
    )
}

/// Builds or substitutes the named `bazel.shipped` trees of the workspace's flake and returns
/// the folder each names.
pub(crate) fn shipped<'n>(
    workspace: &Path,
    names: &[&'n str],
) -> Result<BTreeMap<&'n str, PathBuf>> {
    if names.is_empty() {
        return Ok(BTreeMap::new());
    }
    let printed = host::output(
        command()?
            .args(["build", "--no-link", "--print-out-paths"])
            .args(
                names
                    .iter()
                    .map(|name| format!("{}#{SHIPPED}.{name}", workspace.display())),
            ),
    )?;
    let built: Vec<&str> = printed.lines().map(str::trim).collect();
    names
        .iter()
        .map(|&name| {
            let suffix = format!("{SHIPPED_PREFIX}{name}");
            let pointer = built
                .iter()
                .find(|path| path.ends_with(&suffix))
                .with_context(|| format!("nix built no shipped tree `{name}`"))?;
            let folder = std::fs::canonicalize(pointer)
                .with_context(|| format!("failed to resolve {pointer}"))?;
            Ok((name, folder))
        })
        .collect()
}
