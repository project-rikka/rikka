use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::digest::{Digest, ModelId};
use crate::key::Key;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ModelKind {
    #[default]
    Character,
    Prop,
}

/// What `model.json` says about the whole model.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelInfo {
    pub id: ModelId,
    pub kind: ModelKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub authors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<License>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_outfit: Option<Key>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub levels: BTreeMap<Key, Level>,
}

impl ModelInfo {
    #[must_use]
    pub fn new(id: ModelId, kind: ModelKind, name: impl Into<String>) -> ModelInfo {
        ModelInfo {
            id,
            kind,
            name: name.into(),
            authors: Vec::new(),
            license: None,
            sources: Vec::new(),
            default_outfit: None,
            levels: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct License {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terms: Option<String>,
}

/// Where parts of the model came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Source {
    File {
        name: String,
        sha256: Digest,
    },
    Model {
        name: String,
        id: ModelId,
        fingerprint: Digest,
    },
}

/// A lighter version every part may have a mesh for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Level {
    pub name: String,
}
