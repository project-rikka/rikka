use std::path::Path;
use std::process::Command;

use anyhow::Result;

use crate::environment;
use crate::host;

const CACHE: &str = "rikka";

const TOKEN: &str = "CACHIX_AUTH_TOKEN";

const KEPT_RELEASES: &str = "3";

pub(super) struct Cachix {
    token: String,
}

impl Cachix {
    pub(super) fn new(workspace: &Path) -> Result<Cachix> {
        Ok(Cachix {
            token: environment::secret(workspace, TOKEN)?,
        })
    }

    pub(super) fn push<'p>(&self, paths: impl IntoIterator<Item = &'p Path>) -> Result<()> {
        host::run(self.command()?.args(["push", CACHE]).args(paths))
    }

    pub(super) fn pin(&self, name: &str, path: &Path) -> Result<()> {
        host::run(
            self.command()?
                .args(["pin", CACHE, name])
                .arg(path)
                .args(["--keep-revisions", KEPT_RELEASES]),
        )
    }

    fn command(&self) -> Result<Command> {
        let mut command = host::clean_command(&host::require("cachix")?);
        command.env(TOKEN, &self.token);
        Ok(command)
    }
}
