use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use crate::host;

const BUNDLES: &str = "build.bundles";

const SHIPPED: &str = "build.shipped";

const SHIPPED_PREFIX: &str = "-rikka-shipped-";

pub(crate) fn command() -> Result<Command> {
    let mut command = host::clean_command(&host::require("nix")?);
    command.args(["--extra-experimental-features", "nix-command flakes"]);
    Ok(command)
}

pub(crate) fn realise<'p>(paths: impl IntoIterator<Item = &'p Path>) -> Result<()> {
    host::run(command()?.args(["build", "--no-link"]).args(paths))
}

pub(crate) fn realise_bundle(workspace: &Path, name: &str) -> Result<()> {
    host::run(
        command()?
            .args(["build", "--no-link"])
            .arg(format!("{}#{BUNDLES}.{name}", workspace.display())),
    )
}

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
