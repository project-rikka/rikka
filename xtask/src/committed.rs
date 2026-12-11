use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result};

use crate::bazel::{self, Profile};
use crate::host;

const GENERATED: &str = "generated";

pub(crate) fn refresh(workspace: &Path, target: &str) -> Result<()> {
    let built = bazel::build(workspace, Profile::Dev, [target])?;
    for output in built.files(target)? {
        let destination = workspace.join(committed(&output.name)?);
        host::copy(&output.path, &destination)?;
        host::set_mode(&destination, 0o644)?;
        println!("wrote {}", destination.display());
    }
    Ok(())
}

fn committed(name: &Path) -> Result<PathBuf> {
    let parts: Vec<&str> = name
        .components()
        .filter_map(|component| match component {
            Component::Normal(part) => part.to_str(),
            _ => None,
        })
        .collect();
    let generated = parts
        .iter()
        .position(|part| *part == GENERATED)
        .with_context(|| format!("{} is not under a {GENERATED} folder", name.display()))?;
    Ok(parts[..generated]
        .iter()
        .chain(&parts[generated + 1..])
        .collect())
}
