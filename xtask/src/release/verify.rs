use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::Result;

use crate::dist::SYSTEM;
use crate::host;
use crate::nix;
use crate::release::flake_at;

pub(super) fn verify(workspace: &Path, commit: &str, packages: &[String]) -> Result<Vec<PathBuf>> {
    let flake = flake_at(workspace, commit);
    let packages: Vec<String> = packages
        .iter()
        .map(|package| format!("{flake}#{package}"))
        .collect();
    println!("building every package of {commit}");
    let built = host::output(
        nix::command()?
            .args(["build", "--no-link", "--print-out-paths"])
            .args(&packages)
            .stderr(Stdio::inherit()),
    )?;
    println!("evaluating a system with every component");
    host::run(
        nix::command()?
            .args(["eval", "--raw"])
            .arg(format!("{flake}#checks.{SYSTEM}.module.drvPath")),
    )?;
    println!();
    Ok(built.lines().map(PathBuf::from).collect())
}
