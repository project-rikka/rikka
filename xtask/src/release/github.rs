use std::fmt;
use std::path::PathBuf;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::host;

pub(super) const REPOSITORY: &str = "project-rikka/rikka";

const NOT_FOUND: &str = "release not found";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Absent,
    Draft,
    Published,
}

pub(super) struct GithubRelease {
    tag: String,
}

impl GithubRelease {
    pub(super) fn new(tag: String) -> GithubRelease {
        GithubRelease { tag }
    }

    pub(super) fn state(&self) -> Result<State> {
        let viewed = gh()?
            .args(["release", "view", &self.tag, "--repo", REPOSITORY])
            .args(["--json", "isDraft", "--jq", ".isDraft"])
            .output()
            .context("failed to run gh release view")?;
        if !viewed.status.success() {
            let reason = String::from_utf8_lossy(&viewed.stderr);
            if reason.contains(NOT_FOUND) {
                return Ok(State::Absent);
            }
            bail!("gh release view {self} failed: {}", reason.trim());
        }
        match String::from_utf8_lossy(&viewed.stdout).trim() {
            "true" => Ok(State::Draft),
            "false" => Ok(State::Published),
            printed => bail!("gh release view printed {printed:?} for {self}"),
        }
    }

    pub(super) fn discard_draft(&self) -> Result<()> {
        host::run(gh()?.args([
            "release", "delete", &self.tag, "--repo", REPOSITORY, "--yes",
        ]))
    }

    pub(super) fn publish(&self, title: &str, files: &[PathBuf]) -> Result<()> {
        host::run(
            gh()?
                .args(["release", "create", &self.tag, "--repo", REPOSITORY])
                .args([
                    "--verify-tag",
                    "--title",
                    title,
                    "--generate-notes",
                    "--latest",
                ])
                .args(files),
        )
    }
}

impl fmt::Display for GithubRelease {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{REPOSITORY}@{}", self.tag)
    }
}

pub(super) fn gh() -> Result<Command> {
    Ok(host::clean_command(&host::require("gh")?))
}
