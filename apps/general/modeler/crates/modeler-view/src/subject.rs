use std::collections::BTreeSet;
use std::sync::Arc;

use rikka_rk3d::{
    Document, ElementRef, Key, Mesh, Outfit, OutfitDefinition, Owner, PartRef, Scope,
};

use crate::{Told, words};

/// What the colors of a picture tell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// The materials under a plain light.
    #[default]
    Shaded,
    /// Only the form.
    Clay,
    /// The form with every edge.
    Wire,
    /// Each part in a color of its own.
    Parts,
    /// Blue outsides, red insides.
    Facing,
    /// A checkered UV map: squares show little stretch.
    Checker,
    /// How much one bone holds, from blue to red.
    Weights(ElementRef),
}

/// What is looked at, and how.
#[derive(Clone, Debug)]
pub struct Subject {
    pub document: Arc<Document>,
    pub outfit: Option<Key>,
    pub pose: Option<Key>,
    /// Leaves every other part away, and with them what they hide.
    pub only: Option<BTreeSet<PartRef>>,
    /// Parts that are drawn by someone else. What they hide stays hidden.
    pub without: BTreeSet<PartRef>,
    pub mode: Mode,
}

const SHOWN: &str = "shown";

impl Subject {
    #[must_use]
    pub fn new(document: Arc<Document>) -> Subject {
        let outfit = document.info.default_outfit.clone();
        Subject {
            document,
            outfit,
            pose: None,
            only: None,
            without: BTreeSet::new(),
            mode: Mode::Shaded,
        }
    }

    /// The document as it stands in the pose, and the outfit that shows it.
    pub fn standing(&self) -> Told<(Document, Option<Key>)> {
        let mut document = match &self.pose {
            Some(key) => {
                let pose = self
                    .document
                    .poses
                    .get(key)
                    .ok_or_else(|| format!("there is no pose \"{key}\""))?;
                modeler_figure::posed(&self.document, self.outfit.as_ref(), pose).map_err(words)?
            }
            None => (*self.document).clone(),
        };
        for place in &self.without {
            if let Some(part) = document.part_mut(place) {
                part.mesh = Mesh::new(part.mesh.lineage);
                part.construction = None;
            }
        }
        match &self.only {
            Some(only) => isolated(document, self.outfit.as_ref(), only),
            None => Ok((document, self.outfit.clone())),
        }
    }
}

fn isolated(
    mut document: Document,
    outfit: Option<&Key>,
    only: &BTreeSet<PartRef>,
) -> Told<(Document, Option<Key>)> {
    let resolved = document.resolve(outfit).map_err(words)?;
    let mut definition = OutfitDefinition::new(SHOWN);
    for part in only {
        if document.part(part).is_none() {
            return Err(format!("there is no part {part}"));
        }
        definition.wear.insert(part.clone());
        for (slot, material) in resolved
            .parts
            .get(part)
            .iter()
            .flat_map(|worn| &worn.materials)
        {
            definition
                .materials
                .insert(part.element(slot.clone()), material.clone());
        }
    }
    let is_kept = |morph: &ElementRef| match &morph.scope {
        Scope::Part(part) => only.contains(part),
        Scope::Local | Scope::Owner(_) => false,
    };
    definition.morphs = resolved
        .morphs
        .into_iter()
        .filter(|(morph, value)| *value != 0.0 && is_kept(morph))
        .collect();
    document.body.definition.wear.clear();
    let mut key = Key::new(SHOWN).map_err(words)?;
    let mut number = 1;
    while document.outfits.contains_key(&key) || Owner::is_reserved(&key) {
        number += 1;
        key = Key::new(format!("{SHOWN}-{number}")).map_err(words)?;
    }
    let shown = Outfit {
        definition,
        ..Outfit::default()
    };
    document.outfits.insert(key.clone(), shown);
    Ok((document, Some(key)))
}
