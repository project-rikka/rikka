use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::host;
use crate::release::Version;

const BUILDER: &str = "cargo-rikka";

const MANIFEST: &str = "programs.json";

const ROOT_MARKER: &str = "[workspace.package]";

pub(crate) const BUILD_FOLDER: &str = "target/xtask";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Profile {
    Release,
    Dev,
    Heap,
    Dist,
    Windows,
}

impl Profile {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Release => "release",
            Self::Dev => "dev",
            Self::Heap => "heap",
            Self::Dist => "dist",
            Self::Windows => "windows",
        }
    }

    fn flags(self) -> &'static [&'static str] {
        match self {
            Self::Release => &["--release"],
            Self::Dev => &[],
            Self::Heap => &["--release", "--features=rikka-heap/system"],
            Self::Dist => &["--release", "--portable"],
            Self::Windows => &["--release", "--windows"],
        }
    }
}

#[derive(Debug, Deserialize)]
struct Placed {
    name: String,
    file: PathBuf,
    packages: Vec<String>,
}

#[derive(Debug, Default)]
pub(crate) struct Built {
    programs: BTreeMap<String, Placed>,
}

impl Built {
    pub(crate) fn read<'f>(folders: impl IntoIterator<Item = &'f Path>) -> Result<Self> {
        let mut built = Self::default();
        for folder in folders {
            let placed: Vec<Placed> = host::read_json(&folder.join(MANIFEST))?;
            for mut program in placed {
                program.file = folder.join(program.file);
                built.programs.insert(program.name.clone(), program);
            }
        }
        Ok(built)
    }

    pub(crate) fn program(&self, name: &str) -> Result<&Path> {
        Ok(&self.placed(name)?.file)
    }

    pub(crate) fn packages(&self, name: &str) -> Result<&[String]> {
        Ok(&self.placed(name)?.packages)
    }

    fn placed(&self, name: &str) -> Result<&Placed> {
        self.programs
            .get(name)
            .with_context(|| format!("no build holds the program {name}"))
    }
}

pub(crate) fn workspace() -> Result<PathBuf> {
    let here = std::env::current_dir().context("failed to find the current folder")?;
    here.ancestors()
        .find(|folder| {
            std::fs::read_to_string(folder.join("Cargo.toml"))
                .is_ok_and(|manifest| manifest.contains(ROOT_MARKER))
        })
        .map(Path::to_owned)
        .context("no checkout of Rikka holds the current folder")
}

pub(crate) fn build<'n>(
    workspace: &Path,
    profile: Profile,
    version: Option<Version>,
    programs: impl IntoIterator<Item = &'n str>,
    out: &Path,
) -> Result<Built> {
    let mut names: Vec<&str> = programs.into_iter().collect();
    names.sort_unstable();
    names.dedup();
    let mut command = command(workspace)?;
    command
        .arg("build")
        .args(profile.flags())
        .args(names.iter().map(|name| format!("--program={name}")))
        .arg("--out")
        .arg(out);
    if let Some(version) = version {
        command.arg(format!("--version-name={version}"));
    }
    host::run(&mut command)?;
    Built::read([out])
}

pub(crate) fn development_engine(workspace: &Path) -> Result<PathBuf> {
    let folder = workspace.join(BUILD_FOLDER).join("chromium");
    host::run(command(workspace)?.arg("engine").arg(&folder))?;
    Ok(folder)
}

pub(crate) fn run(workspace: &Path, program: &str, arguments: &[&Path]) -> Result<()> {
    host::run(
        command(workspace)?
            .args(["run", program, "--"])
            .args(arguments),
    )
}

fn command(workspace: &Path) -> Result<Command> {
    let mut command = Command::new(host::require(BUILDER)?);
    command.current_dir(workspace);
    Ok(command)
}
