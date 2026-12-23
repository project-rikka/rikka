use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::key::Key;
use crate::reference::{ElementRef, Selection};

/// How two surfaces are meant to lie where the layers alone do not tell.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Overlap {
    pub region: Selection,
    pub against: Selection,
    pub relation: Relation,
    /// The least gap of `inside` and `outside`, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f32>,
    /// How deep `touch` and `through` may go, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<f32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Relation {
    Inside,
    Outside,
    Touch,
    Through,
    Ignore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FaceKinds {
    Quads,
    Triangles,
    Mixed,
}

/// What a finished part looks like. Conditions that are not written are not checked.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Expectations {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closed: Option<bool>,
    /// Regions whose rims are open on purpose. Any other rim is a hole.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub openings: BTreeSet<ElementRef>,
    /// Pairs of regions that may cut through each other.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub self_intersection: Vec<[ElementRef; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub double_layer: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub rigid: BTreeSet<ElementRef>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub allowed_bones: BTreeSet<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symmetry: Option<Symmetry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<FaceKinds>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_triangles: Option<u32>,
    /// The limits of the lighter meshes.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub level_max_triangles: BTreeMap<Key, u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_influences: Option<u32>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uv: BTreeMap<Key, UvExpectation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub islands: Option<IslandLimit>,
}

impl Expectations {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Expectations::default()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Symmetry {
    pub tolerance: f32,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub except: BTreeSet<ElementRef>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UvExpectation {
    pub overlaps: bool,
    pub mirrored_overlaps: bool,
    pub within_unit: bool,
    pub margin: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandLimit {
    pub min: u32,
    pub max: u32,
}
