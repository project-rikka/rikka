use std::collections::{BTreeMap, BTreeSet};

use rikka_model_core::PartSlot;
use serde::{Deserialize, Serialize};

use super::{Bone, Collider, Constraint, Contact, Expectations, MmdPart, Names, Overlap, Swing};
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::{ElementRef, PartRef, Selection};

/// One mesh with everything that goes when it is taken off.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub definition: PartDefinition,
    pub mesh: Mesh,
    /// Lighter meshes, by the keys of the model's levels.
    pub levels: BTreeMap<Key, Mesh>,
}

/// Everything `part.json` says besides the meshes.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartDefinition {
    pub name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    pub slot: PartSlot,
    /// Larger is further out: the body is 0, underwear about 10, shirts 20, coats 30.
    pub layer: i32,
    /// The bone a mesh without weights moves with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attach: Option<ElementRef>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub requires: BTreeSet<PartRef>,
    pub materials: Vec<PartMaterial>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<Bone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    #[serde(default, skip_serializing_if = "Covers::is_empty")]
    pub covers: Covers,
    /// Morphs of this part that copy a body shape or another morph.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub follows: BTreeMap<ElementRef, ElementRef>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub swings: Vec<Swing>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colliders: Vec<Collider>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub contacts: Vec<Contact>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlaps: Vec<Overlap>,
    #[serde(default, skip_serializing_if = "Expectations::is_empty")]
    pub expect: Expectations,
    #[serde(default, skip_serializing_if = "PartTargets::is_empty")]
    pub targets: PartTargets,
}

impl PartDefinition {
    #[must_use]
    pub fn new(name: impl Into<String>, slot: PartSlot) -> PartDefinition {
        PartDefinition {
            name: name.into(),
            names: Names::new(),
            slot,
            layer: 0,
            attach: None,
            requires: BTreeSet::new(),
            materials: Vec::new(),
            bones: Vec::new(),
            constraints: Vec::new(),
            covers: Covers::default(),
            follows: BTreeMap::new(),
            swings: Vec::new(),
            colliders: Vec::new(),
            contacts: Vec::new(),
            overlaps: Vec::new(),
            expect: Expectations::default(),
            targets: PartTargets::default(),
        }
    }
}

/// A slot faces are assigned to and the material it shows unless an outfit replaces it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartMaterial {
    pub key: Key,
    pub material: ElementRef,
}

/// What wearing a part does to the parts it covers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Covers {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hide: BTreeSet<Selection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub morphs: BTreeMap<ElementRef, f32>,
    /// How far the soles lift the figure, in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_offset: Option<f32>,
}

impl Covers {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.hide.is_empty() && self.morphs.is_empty() && self.floor_offset.is_none()
    }
}

/// Values only one target understands and that leave with the part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PartTargets {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mmd: Option<MmdPart>,
}

impl PartTargets {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mmd.is_none()
    }
}
