use std::collections::BTreeMap;
use std::path::{Component, Path};

use launcher_meta::GameTarget;
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::requirement::Requirement;
use crate::version::Version;

pub const MANIFEST: &str = "rikka-launcher.json";

const DIGEST_LENGTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub version: Version,
    pub game: Game,
    pub client: Asset,
    pub platforms: BTreeMap<String, Platform>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Game {
    pub minecraft: String,
    pub fabric_loader: String,
    pub java: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Asset {
    pub name: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Platform {
    pub natives: Asset,
    pub library: String,
    pub requires: Vec<Requirement>,
    #[serde(default)]
    pub launcher: Option<Asset>,
}

impl Manifest {
    pub fn from_json(bytes: &[u8]) -> Result<Manifest> {
        let manifest: Manifest =
            serde_json::from_slice(bytes).map_err(|error| Error::Manifest(error.to_string()))?;
        manifest.check()?;
        Ok(manifest)
    }

    #[must_use]
    pub fn platform(&self, platform: launcher_meta::Platform) -> Option<&Platform> {
        self.platforms.get(&platform_key(platform))
    }

    fn check(&self) -> Result<()> {
        self.client.check()?;
        for (key, platform) in &self.platforms {
            platform.natives.check()?;
            if let Some(launcher) = &platform.launcher {
                launcher.check()?;
            }
            if !is_relative_path(&platform.library) {
                return Err(Error::Manifest(format!(
                    "the {key} library {:?} is not a path inside its natives",
                    platform.library
                )));
            }
        }
        Ok(())
    }
}

impl Game {
    #[must_use]
    pub fn target(&self) -> GameTarget {
        GameTarget {
            minecraft: self.minecraft.clone(),
            fabric_loader: self.fabric_loader.clone(),
        }
    }
}

impl Asset {
    fn check(&self) -> Result<()> {
        let plain = !self.name.is_empty()
            && !self.name.starts_with('.')
            && self
                .name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'));
        if !plain {
            return Err(Error::Manifest(format!(
                "{:?} is not a plain file name",
                self.name
            )));
        }
        let digest = self.sha256.len() == DIGEST_LENGTH
            && self
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte));
        if !digest {
            return Err(Error::Manifest(format!(
                "{} lists {:?}, which is not a SHA-256 digest",
                self.name, self.sha256
            )));
        }
        Ok(())
    }
}

pub(crate) fn platform_key(platform: launcher_meta::Platform) -> String {
    format!("{}-{}", platform.os.name(), platform.arch.name())
}

pub(crate) fn is_relative_path(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|component| matches!(component, Component::Normal(_)))
}
