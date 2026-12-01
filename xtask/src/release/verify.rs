use std::path::{Path, PathBuf};
use std::process::Stdio;

use anyhow::Result;

use crate::dist::{Release, SYSTEM};
use crate::host;
use crate::nix;

pub(super) fn verify(
    workspace: &Path,
    commit: &str,
    release: &Release,
    installer: &str,
) -> Result<Vec<PathBuf>> {
    let flake = format!("git+file://{}?rev={commit}", workspace.display());
    let packages: Vec<String> = release
        .components
        .keys()
        .map(String::as_str)
        .chain(release.installer.as_ref().map(|_| installer))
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
