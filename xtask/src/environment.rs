use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::host;

const FILE: &str = ".env";

/// Reads a secret from the environment, as CI passes it, or else from the main checkout's `.env`.
pub(crate) fn secret(workspace: &Path, name: &str) -> Result<String> {
    if let Some(value) = std::env::var(name).ok().filter(|value| !value.is_empty()) {
        return Ok(value);
    }
    let file = file(workspace)?;
    let text = host::read(&file)?;
    let value = text
        .lines()
        .filter_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        .map(|value| value.trim_end_matches('\r').trim_matches('"'))
        .next();
    match value {
        Some(value) if !value.is_empty() => Ok(value.to_owned()),
        _ => bail!("{name} is not set in {}", file.display()),
    }
}

fn file(workspace: &Path) -> Result<PathBuf> {
    let mut command = host::clean_command(&host::require("git")?);
    command.current_dir(workspace).args([
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
    ]);
    let common = PathBuf::from(host::output(&mut command)?.trim());
    let checkout = common
        .parent()
        .with_context(|| format!("{} has no parent", common.display()))?;
    Ok(checkout.join(FILE))
}
