use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::bazel::{self, Profile};
use crate::components::COMPONENTS;
use crate::dist::build::FILE_PREFIX;
use crate::host;
use crate::release::Version;

pub(crate) const SYSTEM: &str = "windows-x86_64";

pub(crate) fn windows(
    workspace: &Path,
    version: Version,
    out: &Path,
) -> Result<BTreeMap<&'static str, PathBuf>> {
    let shipped: Vec<(&str, &str)> = COMPONENTS
        .iter()
        .filter_map(|component| component.windows.map(|zip| (component.id, zip)))
        .collect();
    let built = bazel::build_with(
        workspace,
        Profile::Windows,
        &[bazel::version_setting(version)],
        shipped.iter().map(|&(_, zip)| zip),
    )?;
    let mut archives = BTreeMap::new();
    for (id, zip) in shipped {
        let archive = out.join(archive_name(id, version));
        host::copy(built.only(zip)?, &archive)?;
        println!(
            "packed {id} {version} for Windows into {}",
            archive.display()
        );
        archives.insert(id, archive);
    }
    Ok(archives)
}

pub(crate) fn archive_name(id: &str, version: Version) -> String {
    format!("{FILE_PREFIX}{id}-{version}-{SYSTEM}.zip")
}
