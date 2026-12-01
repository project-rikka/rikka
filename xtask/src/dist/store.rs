use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::dist::release::Artifact;
use crate::host;
use crate::nix;

#[derive(Clone, Debug)]
pub(crate) struct Stored {
    pub(crate) artifact: Artifact,
    pub(crate) path: PathBuf,
}

pub(crate) fn add(tree: &Path, name: &str, roots: &Path) -> Result<Stored> {
    let added = host::output(
        nix::command()?
            .args(["store", "add", "--mode", "nar", "--hash-algo", "sha256"])
            .args(["--name", name])
            .arg(tree),
    )?;
    let path = PathBuf::from(added.trim());
    host::run(
        nix::command()?
            .args(["build", "--out-link"])
            .arg(roots.join(name))
            .arg(&path),
    )?;
    let hash = host::output(nix::command()?.args(["hash", "path"]).arg(&path))?;
    Ok(Stored {
        artifact: Artifact {
            name: name.to_owned(),
            hash: hash.trim().to_owned(),
        },
        path,
    })
}
