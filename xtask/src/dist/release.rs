use std::collections::BTreeMap;
use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::host;
use crate::shipped::Offer;

pub(crate) const SYSTEM: &str = "x86_64-linux";

pub(crate) const RELEASE: &str = "nix/dist/release.json";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Artifact {
    pub(crate) name: String,
    pub(crate) hash: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Asset {
    pub(crate) id: String,
    #[serde(flatten)]
    pub(crate) source: Artifact,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Link {
    Flake(String),
    Asset(Asset),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) name: String,
    pub(crate) summary: String,
    pub(crate) offer: Offer,
    pub(crate) version: String,
    pub(crate) revision: String,
    pub(crate) pam: Vec<String>,
    pub(crate) portal: bool,
    pub(crate) templates: Vec<String>,
    pub(crate) links: BTreeMap<String, Link>,
    pub(crate) source: Artifact,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) windows: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Fragment {
    pub(crate) id: String,
    pub(crate) entry: Entry,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct Release {
    pub(crate) components: BTreeMap<String, Entry>,
}

impl Release {
    pub(crate) fn read(path: &Path) -> Result<Release> {
        host::read_json(path)
    }

    pub(crate) fn write(&self, path: &Path) -> Result<()> {
        host::write_json(path, self)
    }

    pub(crate) fn merge(&mut self, fragments: impl IntoIterator<Item = Fragment>) {
        for fragment in fragments {
            self.components.insert(fragment.id, fragment.entry);
        }
    }
}
