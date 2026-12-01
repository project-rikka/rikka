use std::process::Command;

use anyhow::Result;

use crate::host;

pub(crate) fn command() -> Result<Command> {
    let mut command = host::clean_command(&host::require("nix")?);
    command.args(["--extra-experimental-features", "nix-command flakes"]);
    Ok(command)
}
