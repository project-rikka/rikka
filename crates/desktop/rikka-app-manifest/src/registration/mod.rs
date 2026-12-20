#[cfg(unix)]
mod freedesktop;
#[cfg(windows)]
mod windows;

use std::path::PathBuf;

use crate::manifest::Manifest;

#[cfg(unix)]
pub use freedesktop::{RegisteredFile, is_installed_system_wide};

pub(crate) const MANIFESTS: &str = "rikka/apps";

const SERVICE: &str = "--rikka-service";
const STARTUP: &str = "--rikka-startup";
const ACTION: &str = "--rikka-action=";

/// An argument the desktop passes to a registered application's command.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchFlag<'a> {
    /// Started by the session bus: wait for the activation that follows.
    Service,
    /// Started at login.
    Startup,
    /// The person picked a manifest action.
    Action(&'a str),
}

impl<'a> LaunchFlag<'a> {
    #[must_use]
    pub fn parse(argument: &'a str) -> Option<LaunchFlag<'a>> {
        match argument {
            SERVICE => Some(LaunchFlag::Service),
            STARTUP => Some(LaunchFlag::Startup),
            _ => argument
                .strip_prefix(ACTION)
                .filter(|id| !id.is_empty())
                .map(LaunchFlag::Action),
        }
    }

    #[must_use]
    pub fn to_argument(self) -> String {
        match self {
            LaunchFlag::Service => SERVICE.to_owned(),
            LaunchFlag::Startup => STARTUP.to_owned(),
            LaunchFlag::Action(id) => format!("{ACTION}{id}"),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Registration<'m> {
    manifest: &'m Manifest,
    command: &'m [String],
}

impl<'m> Registration<'m> {
    #[must_use]
    pub fn new(manifest: &'m Manifest, command: &'m [String]) -> Registration<'m> {
        Registration { manifest, command }
    }

    #[must_use]
    pub fn manifest(&self) -> &'m Manifest {
        self.manifest
    }

    #[must_use]
    pub fn command(&self) -> &'m [String] {
        self.command
    }

    #[cfg(unix)]
    pub(crate) fn command_with(&self, flag: LaunchFlag<'_>) -> Vec<String> {
        self.command
            .iter()
            .cloned()
            .chain([flag.to_argument()])
            .collect()
    }

    pub(crate) fn manifest_path(&self) -> PathBuf {
        PathBuf::from(MANIFESTS).join(format!("{}.toml", self.manifest.id()))
    }
}
