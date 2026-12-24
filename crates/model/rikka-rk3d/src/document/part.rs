use std::collections::{BTreeMap, BTreeSet};

use rikka_model_core::PartSlot;
use serde::{Deserialize, Serialize};

use super::{
    Bone, Collider, Constraint, Construction, Contact, Expectations, MmdPart, Names, Overlap, Swing,
};
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::{ElementRef, PartRef, Scope, Selection};

/// One of the meshes a part holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MeshPlace {
    /// The finished one that is shown.
    #[default]
    Shown,
    /// The one people edit when modifiers make the finished one.
    Cage,
    /// A lighter version of the finished one.
    Level(Key),
}

/// One mesh with everything that goes when it is taken off.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub definition: PartDefinition,
    pub mesh: Mesh,
    /// What the mesh is made from, when it is not edited itself.
    pub construction: Option<Construction>,
    /// Lighter meshes, by the keys of the model's levels.
    pub levels: BTreeMap<Key, Mesh>,
}

impl Part {
    /// A part whose mesh is edited itself and has no lighter versions.
    #[must_use]
    pub fn new(definition: PartDefinition, mesh: Mesh) -> Part {
        Part {
            definition,
            mesh,
            construction: None,
            levels: BTreeMap::new(),
        }
    }

    /// Every mesh the part holds, the shown one first.
    pub fn meshes(&self) -> impl Iterator<Item = (MeshPlace, &Mesh)> + '_ {
        let cage = self.construction.iter().map(|held| &held.cage);
        let levels = self.levels.iter();
        std::iter::once((MeshPlace::Shown, &self.mesh))
            .chain(cage.map(|cage| (MeshPlace::Cage, cage)))
            .chain(levels.map(|(level, mesh)| (MeshPlace::Level(level.clone()), mesh)))
    }

    pub(crate) fn meshes_mut(&mut self) -> impl Iterator<Item = (MeshPlace, &mut Mesh)> + '_ {
        let cage = self.construction.iter_mut().map(|held| &mut held.cage);
        let levels = self.levels.iter_mut();
        std::iter::once((MeshPlace::Shown, &mut self.mesh))
            .chain(cage.map(|cage| (MeshPlace::Cage, cage)))
            .chain(levels.map(|(level, mesh)| (MeshPlace::Level(level.clone()), mesh)))
    }

    #[must_use]
    pub fn mesh_at(&self, place: &MeshPlace) -> Option<&Mesh> {
        match place {
            MeshPlace::Shown => Some(&self.mesh),
            MeshPlace::Cage => self.construction.as_ref().map(|held| &held.cage),
            MeshPlace::Level(level) => self.levels.get(level),
        }
    }

    /// The mesh people edit: the cage when there is one.
    #[must_use]
    pub fn edited_mesh(&self) -> &Mesh {
        match &self.construction {
            Some(construction) => &construction.cage,
            None => &self.mesh,
        }
    }

    pub fn edited_mesh_mut(&mut self) -> &mut Mesh {
        match &mut self.construction {
            Some(construction) => &mut construction.cage,
            None => &mut self.mesh,
        }
    }

    /// Which material slots of this part, which lies at `place`, hold a material.
    #[must_use]
    pub fn slots_showing(&self, place: &PartRef, material: &ElementRef) -> Vec<bool> {
        let home = Scope::Part(place.clone());
        let slots = self.definition.materials.iter();
        slots
            .map(|slot| slot.material.resolved(&home) == *material)
            .collect()
    }

    /// Which faces of this part, which lies at `place`, show a material.
    #[must_use]
    pub fn faces_showing(&self, place: &PartRef, material: &ElementRef) -> Vec<bool> {
        let slots = self.slots_showing(place, material);
        (0..self.mesh.face_count())
            .map(|face| {
                let slot = self.mesh.face_materials.get(face).copied().unwrap_or(0);
                slots.get(usize::from(slot)).copied().unwrap_or(false)
            })
            .collect()
    }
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
