use std::collections::BTreeSet;
use std::sync::Arc;

use rikka_rk3d::{Document, ElementRef, Key, Scope, compare_branches};
use rikka_surface_paint::carry;

use crate::line::{Base, Made, Start};
use crate::workshop::{Change, Desk};
use crate::{Told, listed, words};

/// Finished meshes and painted images are made anew after joining, so they are no change.
fn without_made(mut document: Document, base: &Document) -> Document {
    let owners: Vec<_> = document.owners().collect();
    for owner in owners {
        let home = Scope::Owner(owner.clone());
        let painted = |document: &Document| -> BTreeSet<Key> {
            let materials = document.materials_of(&owner).into_iter();
            let materials = materials.flat_map(|held| held.materials.values());
            materials
                .filter_map(|material| Some((material, material.paint.as_ref()?)))
                .flat_map(|(material, paint)| {
                    let textures = paint.outputs.keys();
                    textures.filter_map(|slot| material.textures.get(slot))
                })
                .map(|texture| texture.image.resolved(&home))
                .filter(|image| image.scope == home)
                .map(|image| image.key)
                .collect()
        };
        let made = painted(&document);
        let known = painted(base);
        let (Some(held), Some(before)) =
            (document.materials_mut(&owner), base.materials_of(&owner))
        else {
            continue;
        };
        for key in made.intersection(&known) {
            if let (Some(image), Some(before)) = (held.images.get_mut(key), before.images.get(key))
            {
                *image = before.clone();
            }
        }
        for (key, material) in &mut held.materials {
            let before = before.materials.get(key).and_then(|was| was.paint.as_ref());
            if let (Some(paint), Some(before)) = (&mut material.paint, before) {
                paint.baked = before.baked;
            }
        }
    }
    without_built(document, base)
}

fn without_built(mut document: Document, base: &Document) -> Document {
    let places: Vec<_> = document
        .parts()
        .filter(|(_, part)| part.construction.is_some())
        .map(|(place, _)| place)
        .collect();
    for place in places {
        if let Some(before) = base.part(&place)
            && before.construction.is_some()
            && let Some(part) = document.part_mut(&place)
        {
            part.mesh = before.mesh.clone();
            if let (Some(now), Some(before)) = (&mut part.construction, &before.construction) {
                now.built = before.built;
            }
        }
    }
    document
}

/// What is drawn on the surface moves along when a UV map changes, so a move alone is no change.
fn without_moves(mut document: Document, base: &Document) -> Told<Document> {
    let mut moved = document.clone();
    let mut is_drawn_on = false;
    let owners: Vec<_> = document.owners().collect();
    for owner in owners {
        let images = document.materials_of(&owner).map(|held| &held.images);
        for (key, image) in images.into_iter().flatten() {
            let name = ElementRef::owned(owner.clone(), key.clone());
            if let (Some(before), Some(held)) = (base.image(&name), moved.image_mut(&name))
                && before.bytes != image.bytes
            {
                *held = before.clone();
                is_drawn_on = true;
            }
        }
    }
    if !is_drawn_on {
        return Ok(document);
    }
    for name in carry(base, &mut moved).map_err(words)? {
        let is_same = moved.image(&name).map(|image| &image.bytes)
            == document.image(&name).map(|image| &image.bytes);
        if let (true, Some(image), Some(before)) =
            (is_same, document.image_mut(&name), base.image(&name))
        {
            *image = before.clone();
        }
    }
    Ok(document)
}

impl Desk {
    /// Takes a change in that was made to an earlier version, beside whatever came since.
    pub(crate) fn take_in(&mut self, change: Change) -> Told<Made> {
        let Change {
            name,
            base,
            make,
            amends,
        } = change;
        let Base { start, outcome } = base;
        let base = match &start {
            Start::Version(base) => base,
            Start::After(last) => last.get().ok_or("the change before this one was refused")?,
        };
        let current = self.document()?;
        if current.info.id != base.info.id {
            return Err("another model was opened meanwhile".to_owned());
        }
        let mut mine = make(base)?;
        carry(base, &mut mine).map_err(words)?;
        let mut is_joined = false;
        if amends == Some(self.project()?.current()) {
            self.amend(&name, base, mine.clone())?;
        } else if Arc::ptr_eq(&current, base) || *current == **base {
            self.keep(&name, mine.clone(), &[base])?;
        } else {
            let compared = |document: Document| {
                without_moves(document, base).map(|document| without_made(document, base))
            };
            let ours = compared((*current).clone())?;
            let branches =
                compare_branches(base, &ours, &compared(mine.clone())?).map_err(words)?;
            if !branches.conflicts.is_empty() {
                let places = listed(branches.conflicts.iter().map(|one| &one.place));
                return Err(format!("both changed {places}"));
            }
            is_joined = !branches.ours.is_empty();
            let document = ours.apply(&branches.theirs).map_err(words)?;
            self.keep(&name, document, &[base, &mine, &current])?;
        }
        outcome.get_or_init(|| Arc::new(mine));
        Ok(Made {
            version: self.project()?.current(),
            is_joined,
        })
    }
}
