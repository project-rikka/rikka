use std::collections::{BTreeMap, BTreeSet};

use rikka_model_core::PartSlot;
use rikka_rk3d::{
    ElementRef, Expression, Key, License, MorphBind, Outfit, OutfitDefinition, Overlap, Owner,
    PartRef, Relation, Role, Selection,
};
use serde::Deserialize;

use crate::Told;
use crate::bench::{Bench, listed};
use crate::combine::taken_from;
use crate::mesh::partner_of;
use crate::step::Act;
use crate::value::words;

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetPart {
    part: PartRef,
    name: Option<String>,
    slot: Option<PartSlot>,
    layer: Option<i32>,
    attach: Option<String>,
    requires: Option<BTreeSet<PartRef>>,
    hides: Option<BTreeSet<Selection>>,
    morphs: Option<BTreeMap<ElementRef, f32>>,
    floor_offset: Option<f32>,
    closed: Option<bool>,
    openings: Option<BTreeSet<Key>>,
    crossings: Option<Vec<[Key; 2]>>,
    triangles: Option<u32>,
    overlaps: Option<Vec<OverlapAt>>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OverlapAt {
    region: Selection,
    against: Selection,
    relation: Relation,
    clearance: Option<f32>,
    max_depth: Option<f32>,
}

impl Act for SetPart {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let attach = match self.attach.as_deref() {
            Some("none") => Some(None),
            Some(bone) => Some(Some(bench.bone(bone, Some(&self.part))?)),
            None => None,
        };
        let definition = bench.definition(&self.part)?;
        if let Some(name) = &self.name {
            definition.name.clone_from(name);
        }
        definition.slot = self.slot.unwrap_or(definition.slot);
        definition.layer = self.layer.unwrap_or(definition.layer);
        definition.attach = attach.unwrap_or(definition.attach.take());
        if let Some(requires) = &self.requires {
            definition.requires.clone_from(requires);
        }
        if let Some(hides) = &self.hides {
            definition.covers.hide.clone_from(hides);
        }
        if let Some(morphs) = &self.morphs {
            definition.covers.morphs.clone_from(morphs);
        }
        definition.covers.floor_offset = self.floor_offset.or(definition.covers.floor_offset);
        let expect = &mut definition.expect;
        expect.closed = self.closed.or(expect.closed);
        expect.max_triangles = self.triangles.or(expect.max_triangles);
        if let Some(openings) = &self.openings {
            expect.openings = openings.iter().cloned().map(ElementRef::local).collect();
        }
        if let Some(crossings) = &self.crossings {
            expect.self_intersection = crossings
                .iter()
                .map(|pair| pair.clone().map(ElementRef::local))
                .collect();
        }
        if let Some(overlaps) = &self.overlaps {
            definition.overlaps = overlaps
                .iter()
                .map(|overlap| Overlap {
                    region: overlap.region.clone(),
                    against: overlap.against.clone(),
                    relation: overlap.relation,
                    clearance: overlap.clearance,
                    max_depth: overlap.max_depth,
                })
                .collect();
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct CopyPart {
    part: PartRef,
    to: PartRef,
    #[serde(default)]
    mirror: bool,
}

impl Act for CopyPart {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.part(&self.part)?;
        bench.ensure_owner(&self.to.owner);
        bench
            .document
            .copy_part(&self.part, &self.to)
            .map_err(words)?;
        bench.wear(&self.to);
        if self.part.owner != self.to.owner {
            let home = rikka_rk3d::Scope::Owner(self.part.owner.clone());
            for slot in &mut bench.definition(&self.to)?.materials {
                slot.material = slot.material.resolved(&home);
            }
        }
        if !self.mirror {
            return Ok(());
        }
        if !bench.part(&self.to)?.definition.bones.is_empty() {
            return Err(format!(
                "{} has bones of its own; copy it before adding them, or use shape.* with `mirror`",
                self.part
            ));
        }
        let partner = partner_of(bench, &self.to);
        let before = taken_from(bench, &self.to, &self.to)?;
        let after = rikka_mesh_build::mirrored(&before, rikka_mesh_build::Axis::X, &partner);
        bench.put(&self.to, &before, after)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RenamePart {
    part: PartRef,
    to: Key,
}

impl Act for RenamePart {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench
            .document
            .rename_part(&self.part, self.to.clone())
            .map(|_| ())
            .map_err(words)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemovePart {
    part: PartRef,
}

impl Act for RemovePart {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        bench.discard(&self.part)
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetOutfit {
    outfit: Key,
    name: Option<String>,
    extends: Option<Key>,
    wear: Option<BTreeSet<PartRef>>,
    remove: Option<BTreeSet<PartRef>>,
    optional: Option<BTreeSet<PartRef>>,
    replace: Option<BTreeMap<PartRef, PartRef>>,
    materials: Option<BTreeMap<ElementRef, ElementRef>>,
    morphs: Option<BTreeMap<ElementRef, f32>>,
    #[serde(default)]
    default: bool,
}

impl Act for SetOutfit {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if Owner::is_reserved(&self.outfit) {
            return Err("\"body\" is no outfit".to_owned());
        }
        let outfit = bench
            .document
            .outfits
            .entry(self.outfit.clone())
            .or_insert_with(|| Outfit {
                definition: OutfitDefinition::new(self.outfit.as_str()),
                ..Outfit::default()
            });
        let definition = &mut outfit.definition;
        if let Some(name) = &self.name {
            definition.name.clone_from(name);
        }
        definition.extends = self.extends.clone().or(definition.extends.take());
        let sets = [
            (&self.wear, &mut definition.wear),
            (&self.remove, &mut definition.remove),
            (&self.optional, &mut definition.optional),
        ];
        for (asked, held) in sets {
            if let Some(asked) = asked {
                held.clone_from(asked);
            }
        }
        if let Some(replace) = &self.replace {
            definition.replace.clone_from(replace);
        }
        if let Some(materials) = &self.materials {
            definition.materials.clone_from(materials);
        }
        if let Some(morphs) = &self.morphs {
            definition.morphs.clone_from(morphs);
        }
        if self.default {
            bench.document.info.default_outfit = Some(self.outfit.clone());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct RemoveOutfit {
    outfit: Key,
}

impl Act for RemoveOutfit {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        if bench.document.outfits.remove(&self.outfit).is_none() {
            return Err(format!(
                "there is no outfit {}; there are {}",
                self.outfit,
                listed(bench.document.outfits.keys())
            ));
        }
        for note in bench.document.drop_broken_references() {
            bench.note(format!("dropped {note}"));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetModel {
    name: Option<String>,
    authors: Option<Vec<String>>,
    license: Option<String>,
}

impl Act for SetModel {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let info = &mut bench.document.info;
        if let Some(name) = &self.name {
            info.name.clone_from(name);
        }
        if let Some(authors) = &self.authors {
            info.authors.clone_from(authors);
        }
        if let Some(license) = &self.license {
            info.license = Some(License {
                name: license.clone(),
                url: None,
                terms: None,
            });
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
pub(crate) struct SetExpression {
    expression: Key,
    name: Option<String>,
    morphs: Option<BTreeMap<ElementRef, f32>>,
    preset: Option<String>,
    binary: Option<bool>,
}

impl Act for SetExpression {
    fn run(&self, bench: &mut Bench) -> Told<()> {
        let expressions = &mut bench.document.body.expressions;
        let index = expressions
            .iter()
            .position(|expression| expression.key == self.expression);
        let index = index.unwrap_or_else(|| {
            let key = self.expression.clone();
            expressions.push(Expression::new(key.clone(), key.as_str()));
            expressions.len() - 1
        });
        let expression = &mut expressions[index];
        if let Some(name) = &self.name {
            expression.name.clone_from(name);
        }
        if let Some(morphs) = &self.morphs {
            expression.morphs = morphs
                .iter()
                .map(|(morph, weight)| MorphBind {
                    morph: morph.clone(),
                    weight: *weight,
                })
                .collect();
        }
        if let Some(preset) = &self.preset {
            expression
                .roles
                .retain(|role| !matches!(role, Role::Vrm { .. }));
            expression.roles.push(Role::Vrm {
                preset: preset.clone(),
            });
        }
        expression.binary = self.binary.unwrap_or(expression.binary);
        Ok(())
    }
}
