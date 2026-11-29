use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::error::{Error, Result, io};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Linkage {
    Session,
    Portable,
}

impl Linkage {
    pub(crate) fn parse(name: &str) -> Option<Linkage> {
        match name {
            "session" => Some(Linkage::Session),
            "portable" => Some(Linkage::Portable),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Linkages {
    session: BTreeMap<String, String>,
    portable: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Toolchain {
    environment: BTreeMap<String, String>,
    linkage: Linkages,
    pub(crate) libclang: PathBuf,
    pub(crate) wasi_sysroot: PathBuf,
}

impl Toolchain {
    pub(crate) fn read(path: &Path) -> Result<Toolchain> {
        let text = std::fs::read_to_string(path).map_err(io("read", path))?;
        serde_json::from_str(&text).map_err(|source| Error::Toolchain {
            path: path.to_owned(),
            source,
        })
    }

    pub(crate) fn command(&self, program: &str, home: &Path, temporary: &Path) -> Command {
        let mut command = Command::new(program);
        command
            .env_clear()
            .envs(&self.environment)
            .env("HOME", home)
            .env("TMPDIR", temporary)
            .env("LANG", "C.UTF-8")
            .env("TZ", "UTC");
        command
    }

    pub(crate) fn linkage(&self, linkage: Linkage) -> &BTreeMap<String, String> {
        match linkage {
            Linkage::Session => &self.linkage.session,
            Linkage::Portable => &self.linkage.portable,
        }
    }
}

pub(crate) fn run(command: &mut Command) -> Result<()> {
    let program = command.get_program().to_string_lossy().into_owned();
    let status = command.status().map_err(io("run", program.clone()))?;
    if status.success() {
        Ok(())
    } else {
        Err(Error::Failed { program, status })
    }
}
