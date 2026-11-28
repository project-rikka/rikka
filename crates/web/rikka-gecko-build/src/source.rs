use std::path::{Path, PathBuf};

use crate::copy::copy_tree;
use crate::error::{Error, Result, io};
use crate::toolchain::{Toolchain, run};
use crate::work::Work;

const PATCH_SUFFIX: &str = "patch";

const PROJECT: &str = "rikka";

const PROJECT_CONFIG: &str = "config";

const VERSION_FILES: [&str; 2] = [
    "browser/config/version.txt",
    "browser/config/version_display.txt",
];

pub(crate) fn unpack(toolchain: &Toolchain, work: &Work, tarball: &Path) -> Result<()> {
    let firefox = work.firefox();
    std::fs::create_dir_all(&firefox).map_err(io("create", &firefox))?;
    run(toolchain
        .command("tar", &work.home(), &work.temporary())
        .current_dir(&firefox)
        .arg("--extract")
        .arg("--xz")
        .arg("--strip-components=1")
        .arg("--file")
        .arg(tarball))
}

pub(crate) fn patch(toolchain: &Toolchain, work: &Work, patches: &Path) -> Result<()> {
    let mut listed = Vec::new();
    collect_patches(patches, &mut listed)?;
    listed.sort();
    for patch in listed {
        run(toolchain
            .command("patch", &work.home(), &work.temporary())
            .current_dir(work.firefox())
            .args(["--strip=1", "--forward", "--batch", "--silent", "--input"])
            .arg(&patch))?;
    }
    Ok(())
}

pub(crate) fn add_project(work: &Work, project: &Path) -> Result<()> {
    let firefox = work.firefox();
    let installed = firefox.join(PROJECT);
    copy_tree(project, &installed)?;
    let config = installed.join(PROJECT_CONFIG);
    std::fs::create_dir_all(&config).map_err(io("create", &config))?;
    for file in VERSION_FILES {
        let source = firefox.join(file);
        let name = source.file_name().ok_or_else(|| Error::Path {
            path: source.clone(),
        })?;
        let target = config.join(name);
        std::fs::copy(&source, &target).map_err(io("copy", &source))?;
    }
    Ok(())
}

fn collect_patches(folder: &Path, listed: &mut Vec<PathBuf>) -> Result<()> {
    for entry in std::fs::read_dir(folder).map_err(io("list", folder))? {
        let path = entry.map_err(io("list", folder))?.path();
        if path.is_dir() {
            collect_patches(&path, listed)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == PATCH_SUFFIX)
        {
            listed.push(path);
        }
    }
    Ok(())
}
