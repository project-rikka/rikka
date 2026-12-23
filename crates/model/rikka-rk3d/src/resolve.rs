use std::collections::{BTreeMap, BTreeSet};

use crate::document::{Document, OutfitDefinition, Overlap};
use crate::error::{Error, Result};
use crate::key::Key;
use crate::mesh::{Mesh, Morph};
use crate::reference::{ElementRef, Owner, PartRef, Scope, Selected, Selection};

/// What the figure looks like in one outfit, with inheritance and covering worked out.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Resolved {
    pub parts: BTreeMap<PartRef, Worn>,
    /// The value of every morph of every worn part.
    pub morphs: BTreeMap<ElementRef, f32>,
    pub shapes: BTreeMap<Key, f32>,
    /// How far the figure stands above the floor, in metres.
    pub floor_offset: f32,
    /// The overlaps of the outfit itself, with inherited ones it does not restate.
    pub overlaps: Vec<Overlap>,
    /// Instructions without effect and other things worth knowing.
    pub notices: Vec<Notice>,
    fixed: BTreeSet<ElementRef>,
}

/// How a part is worn.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Worn {
    /// The material of every slot, named with its owner.
    pub materials: BTreeMap<Key, ElementRef>,
    pub optional: bool,
    pub hidden: Hidden,
}

/// Which faces other parts cover.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Hidden {
    #[default]
    Nothing,
    Regions(BTreeSet<Key>),
    Everything,
}

impl Hidden {
    fn add(&mut self, region: Option<&Key>) {
        match (&mut *self, region) {
            (Self::Everything, _) => {}
            (_, None) => *self = Self::Everything,
            (Self::Regions(regions), Some(region)) => {
                regions.insert(region.clone());
            }
            (Self::Nothing, Some(region)) => {
                *self = Self::Regions(BTreeSet::from([region.clone()]));
            }
        }
    }

    /// The ids of the hidden faces of a mesh, rising.
    #[must_use]
    pub fn faces(&self, mesh: &Mesh) -> Vec<u32> {
        match self {
            Self::Nothing => Vec::new(),
            Self::Everything => mesh.faces.to_vec(),
            Self::Regions(regions) => {
                let mut faces: Vec<u32> = regions
                    .iter()
                    .filter_map(|region| mesh.regions.get(region))
                    .flat_map(|region| region.faces.iter().copied())
                    .collect();
                faces.sort_unstable();
                faces.dedup();
                faces
            }
        }
    }
}

/// Something about an outfit its author may not expect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The outfit removes or replaces a part that was not worn.
    NotWorn {
        outfit: Key,
        part: PartRef,
    },
    /// The outfit sets something on a part it does not wear.
    WithoutEffect {
        outfit: Key,
        element: String,
    },
    WornTwice {
        outfit: Key,
        part: PartRef,
    },
    /// A covered part or region is not there. This is normal when the body changes.
    CoversNothing {
        part: PartRef,
        covered: Selection,
    },
    /// The part needs another one that is not worn. Exports refuse this.
    MissingRequirement {
        part: PartRef,
        required: PartRef,
    },
    /// Two parts lift the figure by different heights; the larger one is used.
    FloorOffsets {
        part: PartRef,
        other: PartRef,
    },
}

impl std::fmt::Display for Notice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotWorn { outfit, part } => {
                write!(
                    f,
                    "outfit \"{outfit}\" takes off \"{part}\", which is not worn"
                )
            }
            Self::WithoutEffect { outfit, element } => write!(
                f,
                "outfit \"{outfit}\" sets \"{element}\", whose part is not worn"
            ),
            Self::WornTwice { outfit, part } => {
                write!(f, "outfit \"{outfit}\" puts on \"{part}\" twice")
            }
            Self::CoversNothing { part, covered } => {
                write!(f, "\"{part}\" covers \"{covered}\", which is not worn")
            }
            Self::MissingRequirement { part, required } => {
                write!(f, "\"{part}\" needs \"{required}\", which is not worn")
            }
            Self::FloorOffsets { part, other } => {
                write!(f, "\"{part}\" and \"{other}\" lift the figure differently")
            }
        }
    }
}

#[derive(Default)]
struct Wearing {
    parts: BTreeSet<PartRef>,
    optional: BTreeSet<PartRef>,
    materials: BTreeMap<ElementRef, ElementRef>,
    morphs: BTreeMap<ElementRef, f32>,
    body: BTreeMap<Key, f32>,
    overlaps: Vec<Overlap>,
    notices: Vec<Notice>,
}

impl Wearing {
    fn wears(&self, element: &ElementRef) -> bool {
        matches!(&element.scope, Scope::Part(part) if self.parts.contains(part))
    }

    fn put_on(&mut self, outfit: &Key, part: &PartRef) {
        if !self.parts.insert(part.clone()) {
            self.notices.push(Notice::WornTwice {
                outfit: outfit.clone(),
                part: part.clone(),
            });
        }
    }

    fn change(&mut self, key: &Key, owner: &Scope, outfit: &OutfitDefinition) {
        let inherited = self.parts.clone();
        let mut arriving = Vec::new();
        for (old, new) in outfit
            .replace
            .iter()
            .map(|(old, new)| (old, Some(new)))
            .chain(outfit.remove.iter().map(|old| (old, None)))
        {
            match inherited.contains(old) {
                true => {
                    self.parts.remove(old);
                    arriving.extend(new);
                }
                false => self.notices.push(Notice::NotWorn {
                    outfit: key.clone(),
                    part: old.clone(),
                }),
            }
        }
        for part in arriving.into_iter().chain(&outfit.wear) {
            self.put_on(key, part);
        }

        let parts = &self.parts;
        let stays = |element: &ElementRef| matches!(&element.scope, Scope::Part(part) if parts.contains(part));
        let part_stays = |selection: &Selection| match &selection.selected {
            Selected::Part(part) => parts.contains(part),
            Selected::Local | Selected::Slot(_) => true,
        };
        self.optional.retain(|part| parts.contains(part));
        self.materials.retain(|slot, _| stays(slot));
        self.morphs.retain(|morph, _| stays(morph));
        self.overlaps
            .retain(|overlap| part_stays(&overlap.region) && part_stays(&overlap.against));

        for part in &outfit.optional {
            match self.parts.contains(part) {
                true => {
                    self.optional.insert(part.clone());
                }
                false => self.without_effect(key, part),
            }
        }
        for (slot, material) in &outfit.materials {
            match self.wears(slot) {
                true => {
                    self.materials
                        .insert(slot.clone(), material.resolved(owner));
                }
                false => self.without_effect(key, slot),
            }
        }
        for (morph, value) in &outfit.morphs {
            match self.wears(morph) {
                true => {
                    self.morphs.insert(morph.clone(), *value);
                }
                false => self.without_effect(key, morph),
            }
        }
        self.body.extend(
            outfit
                .body
                .iter()
                .map(|(shape, value)| (shape.clone(), *value)),
        );
        for overlap in &outfit.overlaps {
            self.overlaps.retain(|inherited| {
                (&inherited.region, &inherited.against) != (&overlap.region, &overlap.against)
            });
            self.overlaps.push(overlap.clone());
        }
    }

    fn without_effect(&mut self, outfit: &Key, element: &impl ToString) {
        self.notices.push(Notice::WithoutEffect {
            outfit: outfit.clone(),
            element: element.to_string(),
        });
    }
}

impl Document {
    /// Works out what an outfit shows, or the bare body without one.
    pub fn resolve(&self, outfit: Option<&Key>) -> Result<Resolved> {
        self.resolve_without(outfit, &BTreeSet::new())
    }

    /// Like [`Document::resolve`], with some of the optional parts taken off.
    pub fn resolve_without(
        &self,
        outfit: Option<&Key>,
        taken_off: &BTreeSet<PartRef>,
    ) -> Result<Resolved> {
        let mut wearing = Wearing {
            parts: self.body.definition.wear.clone(),
            ..Wearing::default()
        };
        for key in self.lineage_of(outfit)?.into_iter().rev() {
            let owner = Scope::Owner(Owner::Outfit(key.clone()));
            wearing.change(key, &owner, &self.outfits[key].definition);
        }
        let optional = &wearing.optional;
        wearing
            .parts
            .retain(|part| !(taken_off.contains(part) && optional.contains(part)));
        wearing.parts.retain(|part| self.part(part).is_some());
        Ok(self.dressed(wearing))
    }

    fn lineage_of<'d>(&'d self, outfit: Option<&'d Key>) -> Result<Vec<&'d Key>> {
        let mut chain = Vec::new();
        let mut next = outfit;
        while let Some(key) = next {
            let (key, held) = self
                .outfits
                .get_key_value(key)
                .ok_or_else(|| Error::NoOutfit(key.to_string()))?;
            if chain.contains(&key) {
                break;
            }
            chain.push(key);
            next = held.definition.extends.as_ref();
        }
        Ok(chain)
    }

    fn dressed(&self, wearing: Wearing) -> Resolved {
        let mut resolved = Resolved {
            overlaps: wearing.overlaps,
            notices: wearing.notices,
            shapes: self
                .body
                .definition
                .shapes
                .iter()
                .map(|(key, shape)| {
                    let value = wearing.body.get(key).copied().unwrap_or(shape.default);
                    (key.clone(), value.clamp(shape.min, shape.max))
                })
                .collect(),
            ..Resolved::default()
        };
        for place in &wearing.parts {
            let Some(part) = self.part(place) else {
                continue;
            };
            let materials = part
                .definition
                .materials
                .iter()
                .map(|slot| {
                    let chosen = wearing
                        .materials
                        .get(&place.element(slot.key.clone()))
                        .unwrap_or(&slot.material);
                    (slot.key.clone(), chosen.clone())
                })
                .collect();
            resolved.parts.insert(
                place.clone(),
                Worn {
                    materials,
                    optional: wearing.optional.contains(place),
                    hidden: Hidden::Nothing,
                },
            );
        }
        let mut wanted: BTreeMap<ElementRef, f32> = BTreeMap::new();
        self.cover(&mut resolved, &mut wanted);
        self.shape(&resolved.shapes, &mut wanted);
        self.morph(&mut resolved, &wearing.morphs, &wanted);
        resolved.settle(self);
        resolved
    }

    fn cover(&self, resolved: &mut Resolved, wanted: &mut BTreeMap<ElementRef, f32>) {
        let places: Vec<PartRef> = resolved.parts.keys().cloned().collect();
        let mut lifted: Option<(PartRef, f32)> = None;
        for place in &places {
            let Some(part) = self.part(place) else {
                continue;
            };
            for required in &part.definition.requires {
                if !resolved.parts.contains_key(required) {
                    resolved.notices.push(Notice::MissingRequirement {
                        part: place.clone(),
                        required: required.clone(),
                    });
                }
            }
            let covers = &part.definition.covers;
            for covered in &covers.hide {
                let mut found = false;
                for target in self.selected(place, covered, &places) {
                    found = true;
                    if let Some(worn) = resolved.parts.get_mut(&target) {
                        worn.hidden.add(covered.region.as_ref());
                    }
                }
                if !found {
                    resolved.notices.push(Notice::CoversNothing {
                        part: place.clone(),
                        covered: covered.clone(),
                    });
                }
            }
            let home = Scope::Part(place.clone());
            for (morph, &value) in &covers.morphs {
                raise(wanted, morph.resolved(&home), value);
            }
            if let Some(offset) = covers.floor_offset {
                match &lifted {
                    Some((other, height)) if *height != offset => {
                        resolved.notices.push(Notice::FloorOffsets {
                            part: place.clone(),
                            other: other.clone(),
                        });
                        if offset > *height {
                            lifted = Some((place.clone(), offset));
                        }
                    }
                    Some(_) => {}
                    None => lifted = Some((place.clone(), offset)),
                }
            }
        }
        resolved.floor_offset = lifted.map_or(0.0, |(_, height)| height);
    }

    fn selected(&self, home: &PartRef, selection: &Selection, worn: &[PartRef]) -> Vec<PartRef> {
        let has_region = |place: &&PartRef| {
            self.part(place).is_some_and(|part| {
                selection
                    .region
                    .as_ref()
                    .is_none_or(|region| part.mesh.regions.contains_key(region))
            })
        };
        worn.iter()
            .filter(|place| match &selection.selected {
                Selected::Local => *place == home,
                Selected::Part(part) => *place == part,
                Selected::Slot(slot) => {
                    *place != home
                        && self
                            .part(place)
                            .is_some_and(|part| part.definition.slot == *slot)
                }
            })
            .filter(has_region)
            .cloned()
            .collect()
    }

    fn shape(&self, shapes: &BTreeMap<Key, f32>, wanted: &mut BTreeMap<ElementRef, f32>) {
        let home = Scope::Owner(Owner::Body);
        let mut moved: BTreeMap<ElementRef, f32> = BTreeMap::new();
        for (key, shape) in &self.body.definition.shapes {
            for bind in &shape.morphs {
                *moved.entry(bind.morph.resolved(&home)).or_default() += shapes[key] * bind.weight;
            }
        }
        for (morph, value) in moved {
            raise(wanted, morph, value);
        }
    }

    fn morph(
        &self,
        resolved: &mut Resolved,
        explicit: &BTreeMap<ElementRef, f32>,
        wanted: &BTreeMap<ElementRef, f32>,
    ) {
        for place in resolved.parts.keys() {
            let Some(part) = self.part(place) else {
                continue;
            };
            for morph in &part.mesh.morphs {
                let element = place.element(morph.key.clone());
                let value = match (explicit.get(&element), wanted.get(&element)) {
                    (Some(value), _) => {
                        resolved.fixed.insert(element.clone());
                        *value
                    }
                    (None, Some(value)) => *value,
                    (None, None) => morph.default,
                };
                resolved.morphs.insert(element, value);
            }
        }
    }

    fn morph_of(&self, element: &ElementRef) -> Option<&Morph> {
        match &element.scope {
            Scope::Part(part) => self.part(part)?.mesh.morph(element.key.as_str()),
            Scope::Local | Scope::Owner(_) => None,
        }
    }

    /// The morph values while expressions show, each named with its strength.
    #[must_use]
    pub fn expressed(&self, resolved: &Resolved, expressions: &BTreeMap<Key, f32>) -> Resolved {
        let home = Scope::Owner(Owner::Body);
        let mut shown = resolved.clone();
        for (key, weight) in self.expanded(expressions) {
            let Some(expression) = self
                .body
                .expressions
                .iter()
                .find(|expression| expression.key == key)
            else {
                continue;
            };
            for bind in &expression.morphs {
                if let Some(value) = shown.morphs.get_mut(&bind.morph.resolved(&home)) {
                    *value += weight * bind.weight;
                }
            }
        }
        shown.settle(self);
        shown
    }

    /// Rounds binary expressions, applies suppression and spreads weights to the expressions
    /// that others include.
    #[must_use]
    pub fn expanded(&self, expressions: &BTreeMap<Key, f32>) -> BTreeMap<Key, f32> {
        crate::expression::expand(&self.body.expressions, expressions)
    }
}

fn raise(wanted: &mut BTreeMap<ElementRef, f32>, morph: ElementRef, value: f32) {
    wanted
        .entry(morph)
        .and_modify(|held| *held = held.max(value))
        .or_insert(value);
}

impl Resolved {
    /// Whether every worn part has the parts it needs.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        !self
            .notices
            .iter()
            .any(|notice| matches!(notice, Notice::MissingRequirement { .. }))
    }

    /// The morph values the outfit sets itself or inherits.
    pub fn explicit_morphs(&self) -> impl Iterator<Item = (&ElementRef, f32)> {
        self.fixed
            .iter()
            .filter_map(|morph| Some((morph, *self.morphs.get(morph)?)))
    }

    fn settle(&mut self, document: &Document) {
        for (element, value) in &mut self.morphs {
            if let Some(morph) = document.morph_of(element) {
                *value = value.clamp(morph.min, morph.max);
            }
        }
        let following: BTreeMap<ElementRef, ElementRef> = self
            .parts
            .keys()
            .filter_map(|place| Some((place, document.part(place)?)))
            .flat_map(|(place, part)| {
                let home = Scope::Part(place.clone());
                part.definition
                    .follows
                    .iter()
                    .map(|(morph, source)| (morph.resolved(&home), source.resolved(&home)))
                    .collect::<Vec<_>>()
            })
            .filter(|(morph, _)| !self.fixed.contains(morph))
            .collect();
        for morph in following.keys() {
            let source = std::iter::successors(Some(morph), |morph| following.get(*morph))
                .take(following.len() + 1)
                .last();
            let value = source.and_then(|source| match &source.scope {
                Scope::Owner(Owner::Body) => self.shapes.get(&source.key).copied(),
                _ => self
                    .morphs
                    .get(source)
                    .copied()
                    .or_else(|| document.morph_of(source).map(|morph| morph.default)),
            });
            if let (Some(value), Some(held)) = (value, document.morph_of(morph))
                && let Some(slot) = self.morphs.get_mut(morph)
            {
                *slot = value.clamp(held.min, held.max);
            }
        }
    }
}
