use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{Materials, Names, Overlap, Part};
use crate::key::Key;
use crate::reference::{ElementRef, PartRef};

/// One set of clothes, with the parts and materials only it brings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outfit {
    pub definition: OutfitDefinition,
    pub materials: Materials,
    pub parts: BTreeMap<Key, Arc<Part>>,
}

/// How an outfit differs from the one it extends.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutfitDefinition {
    pub name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<Key>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub replace: BTreeMap<PartRef, PartRef>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub remove: BTreeSet<PartRef>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub wear: BTreeSet<PartRef>,
    /// Worn parts that may be taken off within this outfit.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub optional: BTreeSet<PartRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub materials: BTreeMap<ElementRef, ElementRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub morphs: BTreeMap<ElementRef, f32>,
    /// Values of the body's shapes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<Key, f32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlaps: Vec<Overlap>,
}

impl OutfitDefinition {
    #[must_use]
    pub fn new(name: impl Into<String>) -> OutfitDefinition {
        OutfitDefinition {
            name: name.into(),
            ..OutfitDefinition::default()
        }
    }
}
