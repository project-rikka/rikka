use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::dist::{read_json, write_json};
use crate::release::Version;

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Plan {
    pub(super) version: String,
    pub(super) commit: String,
    pub(super) packages: Vec<String>,
    pub(super) sources: BTreeMap<String, PathBuf>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Shipment {
    pub(super) version: String,
    pub(super) files: Vec<PathBuf>,
}

impl Plan {
    pub(super) fn read(path: &Path) -> Result<Plan> {
        read_json(path)
    }

    pub(super) fn write(&self, path: &Path) -> Result<()> {
        write_json(path, self)
    }

    pub(super) fn version(&self) -> Result<Version> {
        Version::parse(&self.version)
    }
}

impl Shipment {
    pub(super) fn read(path: &Path) -> Result<Shipment> {
        read_json(path)
    }

    pub(super) fn write(&self, path: &Path) -> Result<()> {
        write_json(path, self)
    }

    pub(super) fn require_version(&self, plan: &Plan) -> Result<()> {
        if self.version != plan.version {
            bail!(
                "the assets were built as {} but the packages as {}; a tag landed mid-release",
                self.version,
                plan.version
            );
        }
        Ok(())
    }
}
