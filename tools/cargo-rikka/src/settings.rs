use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

const FILE: &str = "rikka-build.toml";
const SECRETS: &str = ".env";
const KEY: &str = "BUILDBUDDY_API_KEY";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Local,
    Remote { jobs: usize },
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    #[serde(default)]
    remote: RemoteSettings,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RemoteSettings {
    enabled: bool,
    jobs: usize,
}

impl Default for RemoteSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            jobs: 240,
        }
    }
}

impl Place {
    pub fn read(folders: &[&Path]) -> Result<Self> {
        for folder in folders {
            let path = folder.join(FILE);
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("failed to read {}", path.display()));
                }
            };
            let Settings { remote } = toml::from_str(&text)
                .with_context(|| format!("failed to parse {}", path.display()))?;
            return Ok(match remote.enabled {
                true => Self::Remote {
                    jobs: remote.jobs.max(1),
                },
                false => Self::Local,
            });
        }
        Ok(Self::Local)
    }
}

pub(crate) fn main_checkout(workspace: &Path) -> Option<PathBuf> {
    let output = Command::new("git")
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .current_dir(workspace)
        .output()
        .ok()
        .filter(|output| output.status.success())?;
    let common = PathBuf::from(String::from_utf8(output.stdout).ok()?.trim_end());
    common.parent().map(Path::to_owned)
}

pub(crate) fn buildbuddy_key(folders: &[&Path]) -> Result<String> {
    if let Some(key) = std::env::var(KEY).ok().filter(|key| !key.is_empty()) {
        return Ok(key);
    }
    for folder in folders {
        let Ok(text) = std::fs::read_to_string(folder.join(SECRETS)) else {
            continue;
        };
        let found = text
            .lines()
            .filter_map(|line| line.strip_prefix(KEY)?.strip_prefix('='))
            .map(|value| value.trim().trim_matches('"'))
            .find(|value| !value.is_empty());
        if let Some(key) = found {
            return Ok(key.to_owned());
        }
    }
    bail!(
        "{FILE} turns remote builds on, but {KEY} is set neither in the environment nor in {SECRETS}"
    )
}
