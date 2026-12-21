use std::path::Path;

use anyhow::{Result, bail};

use crate::dist::release::{Fragment, RELEASE, Release};
use crate::{host, tree};

pub(crate) fn publish(entries: &Path, into: &Path) -> Result<()> {
    let fragments = fragments(entries)?;
    if fragments.is_empty() {
        bail!("{} holds no built components", entries.display());
    }
    let path = into.join(RELEASE);
    let mut release = Release::read(&path)?;
    let count = fragments.len();
    release.merge(fragments);
    release.write(&path)?;
    println!("merged {count} components into {}", path.display());
    Ok(())
}

fn fragments(entries: &Path) -> Result<Vec<Fragment>> {
    let mut fragments = Vec::new();
    for file in tree::listed(entries)? {
        if file
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            fragments.push(host::read_json(&file)?);
        }
    }
    Ok(fragments)
}
