use std::path::Path;
use std::process::Command;

use anyhow::{Result, bail};

use crate::host;

pub(crate) fn require_published(workspace: &Path) -> Result<()> {
    let changed = host::output(git(workspace)?.args(["status", "--porcelain"]))?;
    if !changed.trim().is_empty() {
        bail!("the checkout has uncommitted changes; commit and push them before releasing");
    }
    host::run(git(workspace)?.args(["fetch", "--quiet", "origin"]))?;
    let branches = host::output(git(workspace)?.args([
        "branch",
        "--remotes",
        "--list",
        "origin/*",
        "--contains",
        "HEAD",
    ]))?;
    if branches.trim().is_empty() {
        bail!(
            "HEAD is on no branch of origin; push it before releasing so every build names a public revision"
        );
    }
    Ok(())
}

fn git(workspace: &Path) -> Result<Command> {
    let mut command = host::clean_command(&host::require("git")?);
    command.current_dir(workspace);
    Ok(command)
}
