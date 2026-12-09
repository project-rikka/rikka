mod patches;
mod tree;
mod upstream;

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use self::patches::Patches;
use self::tree::Tree;
use self::upstream::Upstream;
use crate::mirror::{copy_changed, mirror};
use crate::{host, nix};

const ENGINE: &str = "engine/gecko";

const TOOLCHAIN_NIXPKGS: &str = "nixpkgs-gecko";

const WORK: &str = ".bazel/gecko";

const FIREFOX: &str = "firefox";

const STAMP: &str = "applied";

const PATCHES: &str = "patches";

const PROJECT: &str = "rikka";

const PROJECT_CONFIG: &str = "config";

const VERSION_FILES: [&str; 2] = [
    "browser/config/version.txt",
    "browser/config/version_display.txt",
];

pub(crate) struct Engine {
    workspace: PathBuf,
    source: PathBuf,
    work: PathBuf,
    tree: Tree,
    patches: Patches,
}

impl Engine {
    pub(crate) fn new(workspace: &Path, work: Option<PathBuf>) -> Engine {
        let source = workspace.join(ENGINE);
        let work = work.unwrap_or_else(|| workspace.join(WORK));
        Engine {
            tree: Tree::new(work.join(FIREFOX)),
            patches: Patches::new(source.join(PATCHES)),
            workspace: workspace.to_owned(),
            source,
            work,
        }
    }

    pub(crate) fn assemble(&self) -> Result<()> {
        let upstream = Upstream::read(&self.source)?;
        let replaced = self.tree.check_out(&upstream)?;
        let stamp = self.patches.stamp(&upstream.commit)?;
        if replaced || self.stamp()?.as_deref() != Some(stamp.as_str()) {
            eprintln!("applying the patches to Firefox {}", upstream.version);
            self.patches.apply(&self.tree)?;
            self.write_stamp(&stamp)?;
        }
        let project = self.tree.root().join(PROJECT);
        mirror(&self.source.join(PROJECT), &project, &[PROJECT_CONFIG])?;
        for file in VERSION_FILES {
            let source = self.tree.root().join(file);
            let name = source.file_name().context("version files have names")?;
            copy_changed(&source, &project.join(PROJECT_CONFIG).join(name))?;
        }
        eprintln!("assembled Gecko in {}", self.tree.root().display());
        Ok(())
    }

    pub(crate) fn export_patches(&self) -> Result<()> {
        let upstream = Upstream::read(&self.source)?;
        if self.stamp()? != Some(self.patches.stamp(&upstream.commit)?) {
            bail!(
                "{} does not hold the current patches; run `bazel run //xtask -- gecko assemble` \
                 before editing it",
                self.tree.root().display()
            );
        }
        self.patches.export(&self.tree, PROJECT, &BTreeSet::new())?;
        self.write_stamp(&self.patches.stamp(&upstream.commit)?)
    }

    pub(crate) fn follow(&self) -> Result<()> {
        let upstream = Upstream::read(&self.source)?;
        let Some(latest) = upstream.latest()? else {
            eprintln!("Firefox {} is the latest release", upstream.version);
            return Ok(());
        };
        eprintln!(
            "rebasing from Firefox {} onto {} ({})",
            upstream.version, latest.version, latest.commit
        );
        self.tree.check_out(&upstream)?;
        self.patches.apply(&self.tree)?;
        let patched = self
            .tree
            .commit_all(&format!("Rikka patches on Firefox {}", upstream.version))?;
        self.tree.move_to(&latest.commit)?;
        let conflicted = self.tree.carry(&patched)?;
        for file in &conflicted {
            eprintln!(
                "resolve {}, then run `bazel run //xtask -- gecko export-patches`",
                self.tree.root().join(file).display()
            );
        }
        let held: BTreeSet<String> = conflicted.iter().cloned().collect();
        self.patches.export(&self.tree, PROJECT, &held)?;
        latest.write(&self.source)?;
        nix::lock_at_nixpkgs(&self.workspace, TOOLCHAIN_NIXPKGS)?;
        self.write_stamp(&self.patches.stamp(&latest.commit)?)?;
        for file in conflicted {
            println!("{file}.patch");
        }
        Ok(())
    }

    fn stamp(&self) -> Result<Option<String>> {
        let path = self.work.join(STAMP);
        if !path.is_file() {
            return Ok(None);
        }
        Ok(Some(host::read(&path)?.trim().to_owned()))
    }

    fn write_stamp(&self, stamp: &str) -> Result<()> {
        host::write(&self.work.join(STAMP), format!("{stamp}\n"))
    }
}
