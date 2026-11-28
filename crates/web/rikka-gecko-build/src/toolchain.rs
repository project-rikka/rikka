use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Deserialize;

use crate::error::{Error, Result, io};

#[derive(Debug, Deserialize)]
pub(crate) struct Toolchain {
    environment: BTreeMap<String, String>,
    pub(crate) libclang: PathBuf,
    pub(crate) wasi_sysroot: PathBuf,
    pub(crate) onnx_runtime: PathBuf,
    pub(crate) runpath: String,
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
