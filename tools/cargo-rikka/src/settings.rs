use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

const SECRETS: &str = ".env";
pub(crate) const KEY: &str = "BUILDBUDDY_API_KEY";

#[derive(Clone, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Key {
    fn from(key: &str) -> Self {
        Self(key.to_owned())
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Key(hidden)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Local,
    Remote(Key),
}

impl Place {
    pub fn choose(environment: Option<&str>, folders: &[&Path]) -> Result<Self> {
        if let Some(key) = environment {
            return Ok(Self::from_key(key));
        }
        for folder in folders {
            let path = folder.join(SECRETS);
            let text = match std::fs::read_to_string(&path) {
                Ok(text) => text,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("failed to read {}", path.display()));
                }
            };
            let named = text
                .lines()
                .find_map(|line| line.strip_prefix(KEY)?.strip_prefix('='));
            if let Some(key) = named {
                return Ok(Self::from_key(key));
            }
        }
        Ok(Self::Local)
    }

    fn from_key(key: &str) -> Self {
        match key.trim().trim_matches('"') {
            "" => Self::Local,
            key => Self::Remote(key.into()),
        }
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
