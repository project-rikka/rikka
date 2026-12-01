use std::path::Path;

use anyhow::Result;

use crate::host;
use crate::mirror::mirror;
use crate::release::git::Git;
use crate::release::github::{self, REPOSITORY as SOURCE};

const REPOSITORY: &str = "project-rikka/packages";

const FORWARDING: &str = "nix/forwarding";

const KEPT: &[&str] = &[".git"];

pub(super) fn forward(workspace: &Path, checkout: &Path) -> Result<()> {
    host::remove(checkout)?;
    host::create_parent(checkout)?;
    host::run(
        github::gh()?
            .args(["repo", "clone", REPOSITORY])
            .arg(checkout)
            .args(["--", "--quiet"]),
    )?;
    mirror(&workspace.join(FORWARDING), checkout, KEPT)?;
    let git = Git::at(checkout);
    if git.commit_all(&format!("Forward to github:{SOURCE}"))? {
        git.push_head()?;
        println!("{REPOSITORY} now forwards to github:{SOURCE}");
    }
    Ok(())
}
