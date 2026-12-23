use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::change::{Changes, Rename};
use crate::digest::Lineage;
use crate::document::{Document, Outfit, OutfitDefinition, Part};
use crate::error::Error;
use crate::key::{Key, KeyMaker};
use crate::reference::{ElementRef, Owner, PartRef, Scope, Selected, Selection};
use crate::validate::Index;
use crate::visit::{self, ElementKind, Reference, Site};

/// The kind of element an operation means, as keys are only unique within one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementNames {
    Bone,
    Morph,
    Material,
    Image,
    Region,
    Collider,
    MmdBody,
    Shape,
    Expression,
}

/// Why an operation on the structure of a document was refused.
#[derive(Debug, thiserror::Error)]
pub enum EditError {
    #[error("\"{0}\" does not exist")]
    Missing(String),
    #[error("\"{0}\" exists already")]
    Taken(String),
    #[error("\"{key}\" is still used by {}", .users.join(", "))]
    InUse { key: String, users: Vec<String> },
    #[error(transparent)]
    Document(#[from] Error),
    #[error("no random numbers: {0}")]
    Random(#[from] getrandom::Error),
}

type Edited<T> = std::result::Result<T, EditError>;

fn renamed(rename: Rename) -> Changes {
    Changes {
        renames: vec![rename],
        ..Changes::default()
    }
}

fn user(site: &Site) -> String {
    match site.subject.is_empty() {
        true => site.document.clone(),
        false => format!("{} {}", site.document, site.subject),
    }
}

impl Document {
    fn replace_owner(&mut self, from: &Owner, to: &Owner) {
        let part = |part: &mut PartRef| {
            if part.owner == *from {
                part.owner = to.clone();
            }
        };
        visit::visit(self, &mut |_, reference| {
            match reference {
                Reference::Part(held) => part(held),
                Reference::Element(_, element) => match &mut element.scope {
                    Scope::Part(held) => part(held),
                    Scope::Owner(owner) if owner == from => *owner = to.clone(),
                    Scope::Owner(_) | Scope::Local => {}
                },
                Reference::Selection(selection) => {
                    if let Selected::Part(held) = &mut selection.selected {
                        part(held);
                    }
                }
                Reference::Outfit(key) => {
                    if Some(&*key) == from.outfit()
                        && let Some(new) = to.outfit()
                    {
                        *key = new.clone();
                    }
                }
                _ => {}
            }
            true
        });
    }

    /// Gives an outfit another key, everywhere.
    pub fn rename_outfit(&mut self, from: &Key, to: Key) -> Edited<Changes> {
        if self.outfits.contains_key(&to) || Owner::is_reserved(&to) {
            return Err(EditError::Taken(to.to_string()));
        }
        let outfit = self
            .outfits
            .remove(from)
            .ok_or_else(|| EditError::Missing(from.to_string()))?;
        self.outfits.insert(to.clone(), outfit);
        self.replace_owner(&Owner::Outfit(from.clone()), &Owner::Outfit(to.clone()));
        for approval in &mut self.approvals {
            if approval.outfit.as_ref() == Some(from) {
                approval.outfit = Some(to.clone());
            }
        }
        self.move_approvals(|part| {
            if part.owner.outfit() == Some(from) {
                part.owner = Owner::Outfit(to.clone());
            }
        });
        Ok(renamed(Rename::Outfit {
            from: from.clone(),
            to,
        }))
    }

    /// Gives a part another key, everywhere.
    pub fn rename_part(&mut self, from: &PartRef, to: Key) -> Edited<Changes> {
        let new = PartRef::new(from.owner.clone(), to);
        if self.part(&new).is_some() {
            return Err(EditError::Taken(new.to_string()));
        }
        let missing = || EditError::Missing(from.to_string());
        let parts = self.parts_mut(&from.owner).ok_or_else(missing)?;
        let part = parts.remove(&from.part).ok_or_else(missing)?;
        parts.insert(new.part.clone(), part);
        let change = |part: &mut PartRef| {
            if part == from {
                *part = new.clone();
            }
        };
        visit::visit(self, &mut |_, reference| {
            match reference {
                Reference::Part(held) => change(held),
                Reference::Element(_, element) => {
                    if let Scope::Part(held) = &mut element.scope {
                        change(held);
                    }
                }
                Reference::Selection(selection) => {
                    if let Selected::Part(held) = &mut selection.selected {
                        change(held);
                    }
                }
                _ => {}
            }
            true
        });
        self.move_approvals(change);
        Ok(renamed(Rename::Part {
            from: from.clone(),
            to: new,
        }))
    }

    /// Gives a bone, morph, material or other element another key, everywhere.
    pub fn rename_element(
        &mut self,
        names: ElementNames,
        from: &ElementRef,
        to: Key,
    ) -> Edited<Changes> {
        let new = ElementRef {
            scope: from.scope.clone(),
            key: to.clone(),
        };
        if self.has_element(names, &new) {
            return Err(EditError::Taken(new.to_string()));
        }
        if !self.has_element(names, from) {
            return Err(EditError::Missing(from.to_string()));
        }
        self.rekey(names, from, &to);
        let is_kind = |kind: ElementKind| match names {
            ElementNames::Bone => kind == ElementKind::Bone,
            ElementNames::Morph => matches!(kind, ElementKind::Morph | ElementKind::Control),
            ElementNames::Material => kind == ElementKind::Material,
            ElementNames::Image => kind == ElementKind::Image,
            ElementNames::Region => kind == ElementKind::Region,
            ElementNames::Collider => kind == ElementKind::Collider,
            ElementNames::MmdBody => kind == ElementKind::MmdBody,
            ElementNames::Shape => kind == ElementKind::Control,
            ElementNames::Expression => false,
        };
        visit::visit(self, &mut |site, reference| {
            match reference {
                Reference::Element(kind, element)
                    if is_kind(kind) && element.resolved(&site.home) == *from =>
                {
                    element.key = to.clone();
                }
                Reference::Shape(key) if names == ElementNames::Shape && *key == from.key => {
                    *key = to.clone();
                }
                Reference::Expression(key)
                    if names == ElementNames::Expression && *key == from.key =>
                {
                    *key = to.clone();
                }
                Reference::Selection(selection) if names == ElementNames::Region => {
                    let holder = match (&selection.selected, &site.home) {
                        (Selected::Part(part), _) | (Selected::Local, Scope::Part(part)) => {
                            Some(part)
                        }
                        _ => None,
                    };
                    if holder.is_some_and(|part| from.scope == Scope::Part(part.clone()))
                        && selection.region.as_ref() == Some(&from.key)
                    {
                        selection.region = Some(to.clone());
                    }
                }
                _ => {}
            }
            true
        });
        Ok(renamed(Rename::Element {
            names,
            from: from.clone(),
            to: new,
        }))
    }

    /// Whether an element exists, named as seen from outside its document.
    #[must_use]
    pub fn has_element(&self, names: ElementNames, element: &ElementRef) -> bool {
        let is_body = element.scope == Scope::Owner(Owner::Body);
        let kind = match names {
            ElementNames::Expression => {
                return is_body
                    && self
                        .body
                        .expressions
                        .iter()
                        .any(|expression| expression.key == element.key);
            }
            ElementNames::Shape => {
                return is_body && self.body.definition.shapes.contains_key(&element.key);
            }
            ElementNames::Bone => ElementKind::Bone,
            ElementNames::Morph => ElementKind::Morph,
            ElementNames::Material => ElementKind::Material,
            ElementNames::Image => ElementKind::Image,
            ElementNames::Region => ElementKind::Region,
            ElementNames::Collider => ElementKind::Collider,
            ElementNames::MmdBody => ElementKind::MmdBody,
        };
        Index::new(self).holds(kind, element)
    }

    fn rekey(&mut self, names: ElementNames, from: &ElementRef, to: &Key) {
        let old = &from.key;
        match &from.scope {
            Scope::Local => {}
            Scope::Owner(owner) => match (names, self.materials_mut(owner)) {
                (ElementNames::Material, Some(held)) => {
                    move_key(&mut held.materials, old, to);
                }
                (ElementNames::Image, Some(held)) => move_key(&mut held.images, old, to),
                (ElementNames::Shape, _) => {
                    move_key(&mut self.body.definition.shapes, old, to);
                }
                (ElementNames::Bone, _) => {
                    let bones = &mut self.body.skeleton.bones;
                    set_key(bones.iter_mut().map(|bone| &mut bone.key), old, to);
                }
                (ElementNames::Collider, _) => {
                    let colliders = &mut self.body.skeleton.colliders;
                    set_key(colliders.iter_mut().map(|held| &mut held.key), old, to);
                }
                (ElementNames::Expression, _) => {
                    let expressions = &mut self.body.expressions;
                    set_key(expressions.iter_mut().map(|held| &mut held.key), old, to);
                }
                _ => {}
            },
            Scope::Part(place) => {
                let Some(part) = self.part_mut(place) else {
                    return;
                };
                let definition = &mut part.definition;
                let meshes = std::iter::once(&mut part.mesh).chain(part.levels.values_mut());
                match names {
                    ElementNames::Bone => {
                        let bones = &mut definition.bones;
                        set_key(bones.iter_mut().map(|bone| &mut bone.key), old, to);
                    }
                    ElementNames::Collider => {
                        let colliders = &mut definition.colliders;
                        set_key(colliders.iter_mut().map(|held| &mut held.key), old, to);
                    }
                    ElementNames::MmdBody => {
                        if let Some(mmd) = &mut definition.targets.mmd {
                            set_key(mmd.bodies.iter_mut().map(|held| &mut held.key), old, to);
                        }
                    }
                    ElementNames::Morph => {
                        for mesh in meshes {
                            let morphs = &mut mesh.morphs;
                            set_key(morphs.iter_mut().map(|held| &mut held.key), old, to);
                        }
                    }
                    ElementNames::Region => {
                        for mesh in meshes {
                            move_key(&mut mesh.regions, old, to);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn move_approvals(&mut self, change: impl Fn(&mut PartRef)) {
        for approval in &mut self.approvals {
            approval.subjects = std::mem::take(&mut approval.subjects)
                .into_iter()
                .map(|mut subject| {
                    if let Selected::Part(part) = &mut subject.selected {
                        change(part);
                    }
                    subject
                })
                .collect();
        }
        self.approvals
            .sort_by(|one, other| one.place().cmp(&other.place()));
    }

    fn users(&self, uses: impl Fn(&Site, &Reference<'_>) -> bool) -> Vec<String> {
        let mut users = Vec::new();
        visit::visit(&mut self.clone(), &mut |site, reference| {
            if uses(site, &reference) {
                let user = user(site);
                if users.last() != Some(&user) {
                    users.push(user);
                }
            }
            true
        });
        users.sort_unstable();
        users.dedup();
        users
    }

    /// Where a part is named outside itself: outfits, covers, overlaps and other parts.
    #[must_use]
    pub fn users_of_part(&self, part: &PartRef) -> Vec<String> {
        let home = Scope::Part(part.clone());
        self.users(|site, reference| {
            site.home != home
                && match reference {
                    Reference::Part(held) => *held == part,
                    Reference::Element(_, element) => element.scope == home,
                    Reference::Selection(selection) => {
                        selection.selected == Selected::Part(part.clone())
                    }
                    Reference::Slot(held, _) => *held == Some(part),
                    _ => false,
                }
        })
    }

    /// Removes a part nothing else uses.
    pub fn remove_part(&mut self, part: &PartRef) -> Edited<Arc<Part>> {
        let missing = || EditError::Missing(part.to_string());
        self.part(part).ok_or_else(missing)?;
        let users = self.users_of_part(part);
        if !users.is_empty() {
            return Err(EditError::InUse {
                key: part.to_string(),
                users,
            });
        }
        let parts = self.parts_mut(&part.owner).ok_or_else(missing)?;
        parts.remove(&part.part).ok_or_else(missing)
    }

    /// Removes an outfit whose parts and materials no other outfit borrows.
    pub fn remove_outfit(&mut self, key: &Key) -> Edited<Outfit> {
        if !self.outfits.contains_key(key) {
            return Err(EditError::Missing(key.to_string()));
        }
        let owner = Owner::Outfit(key.clone());
        let belongs = |scope: &Scope| match scope {
            Scope::Owner(held) => *held == owner,
            Scope::Part(part) => part.owner == owner,
            Scope::Local => false,
        };
        let folder = format!("outfits/{key}/");
        let users = self.users(|site, reference| {
            !site.document.starts_with(&folder)
                && match reference {
                    Reference::Part(part) => part.owner == owner,
                    Reference::Element(_, element) => belongs(&element.scope),
                    Reference::Outfit(outfit) => *outfit == key,
                    Reference::Selection(selection) => {
                        matches!(&selection.selected, Selected::Part(part) if part.owner == owner)
                    }
                    Reference::Slot(part, _) => part.is_some_and(|part| part.owner == owner),
                    _ => false,
                }
        });
        if !users.is_empty() {
            return Err(EditError::InUse {
                key: key.to_string(),
                users,
            });
        }
        self.outfits
            .remove(key)
            .ok_or_else(|| EditError::Missing(key.to_string()))
    }

    /// Copies a part, with a lineage of its own, into the body or an outfit.
    pub fn copy_part(&mut self, from: &PartRef, to: &PartRef) -> Edited<()> {
        if self.part(to).is_some() {
            return Err(EditError::Taken(to.to_string()));
        }
        let missing = || EditError::Missing(from.to_string());
        let mut part = self.part(from).ok_or_else(missing)?.clone();
        part.mesh = part.mesh.separated(Lineage::random()?);
        for mesh in part.levels.values_mut() {
            *mesh = mesh.separated(Lineage::random()?);
        }
        let parts = self
            .parts_mut(&to.owner)
            .ok_or_else(|| EditError::Missing(to.owner.as_str().to_owned()))?;
        parts.insert(to.part.clone(), Arc::new(part));
        Ok(())
    }

    /// Makes an outfit stand alone: it extends nothing and wears its own copies of every part
    /// and material it borrowed. It looks the same afterwards.
    pub fn detach_outfit(&mut self, key: &Key) -> Edited<()> {
        let resolved = self.resolve(Some(key))?;
        let owner = Owner::Outfit(key.clone());
        let held = self
            .outfits
            .get(key)
            .ok_or_else(|| EditError::Missing(key.to_string()))?;
        let mut names = KeyMaker::with_taken(held.parts.keys());
        let mut places: BTreeMap<PartRef, PartRef> = BTreeMap::new();
        for part in resolved.parts.keys() {
            let place = match part.owner == owner || part.owner == Owner::Body {
                true => part.clone(),
                false => PartRef::new(owner.clone(), names.make(part.part.as_str(), "part")),
            };
            places.insert(part.clone(), place);
        }
        let borrowed: BTreeMap<PartRef, PartRef> = places
            .iter()
            .filter(|(from, to)| from != to)
            .map(|(from, to)| (from.clone(), to.clone()))
            .collect();
        for (from, to) in &borrowed {
            self.copy_part(from, to)?;
        }
        let moved = |element: &ElementRef| match &element.scope {
            Scope::Part(part) => match places.get(part) {
                Some(place) => place.element(element.key.clone()),
                None => element.clone(),
            },
            _ => element.clone(),
        };
        let materials: BTreeMap<ElementRef, ElementRef> = resolved
            .parts
            .iter()
            .flat_map(|(part, worn)| {
                let slots = self
                    .part(part)
                    .map(|held| held.definition.materials.clone())
                    .unwrap_or_default();
                worn.materials
                    .iter()
                    .filter(move |(slot, material)| {
                        slots
                            .iter()
                            .any(|held| held.key == **slot && held.material != **material)
                    })
                    .map(|(slot, material)| (places[part].element(slot.clone()), material.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let held = &self.outfits[key];
        let base = &self.body.definition.wear;
        let worn: BTreeSet<PartRef> = places.values().cloned().collect();
        let definition = OutfitDefinition {
            name: held.definition.name.clone(),
            names: held.definition.names.clone(),
            extends: None,
            replace: BTreeMap::new(),
            remove: base.difference(&worn).cloned().collect(),
            wear: worn.difference(base).cloned().collect(),
            optional: resolved
                .parts
                .iter()
                .filter(|(_, worn)| worn.optional)
                .map(|(part, _)| places[part].clone())
                .collect(),
            materials,
            morphs: resolved
                .explicit_morphs()
                .map(|(morph, value)| (moved(morph), value))
                .collect(),
            body: resolved.shapes.clone(),
            overlaps: resolved
                .overlaps
                .iter()
                .cloned()
                .map(|mut overlap| {
                    for selection in [&mut overlap.region, &mut overlap.against] {
                        if let Selected::Part(part) = &mut selection.selected
                            && let Some(place) = places.get(part)
                        {
                            *part = place.clone();
                        }
                    }
                    overlap
                })
                .collect(),
        };
        if let Some(outfit) = self.outfits.get_mut(key) {
            outfit.definition = definition;
        }
        self.borrow_from_copies(&owner, &borrowed);
        self.own_materials(key)
    }

    fn borrow_from_copies(&mut self, owner: &Owner, copies: &BTreeMap<PartRef, PartRef>) {
        let folder = format!("outfits/{}/", owner.as_str());
        visit::visit(self, &mut |site, reference| {
            if !site.document.starts_with(&folder) {
                return true;
            }
            let held = match reference {
                Reference::Part(part) => Some(part),
                Reference::Element(_, element) => match &mut element.scope {
                    Scope::Part(part) => Some(part),
                    _ => None,
                },
                Reference::Selection(selection) => match &mut selection.selected {
                    Selected::Part(part) => Some(part),
                    _ => None,
                },
                _ => None,
            };
            if let Some(part) = held
                && let Some(copy) = copies.get(part)
            {
                *part = copy.clone();
            }
            true
        });
    }

    fn own_materials(&mut self, key: &Key) -> Edited<()> {
        let owner = Owner::Outfit(key.clone());
        let folder = format!("outfits/{key}/");
        let foreign = |scope: &Scope| match scope {
            Scope::Owner(held @ Owner::Outfit(_)) if *held != owner => Some(held.clone()),
            _ => None,
        };
        for kind in [ElementKind::Material, ElementKind::Image] {
            let mut wanted: BTreeSet<ElementRef> = BTreeSet::new();
            visit::visit(&mut self.clone(), &mut |site, reference| {
                if site.document.starts_with(&folder)
                    && let Reference::Element(held, element) = reference
                    && held == kind
                    && foreign(&element.scope).is_some()
                {
                    wanted.insert(element.clone());
                }
                true
            });
            let mut copies: BTreeMap<ElementRef, ElementRef> = BTreeMap::new();
            for element in wanted {
                let Some(from) = foreign(&element.scope) else {
                    continue;
                };
                let Some(source) = self.materials_of(&from).cloned() else {
                    continue;
                };
                let Some(outfit) = self.outfits.get_mut(key) else {
                    continue;
                };
                let held = &mut outfit.materials;
                let name = element.key.as_str();
                let copy = match kind {
                    ElementKind::Image => {
                        let copy = KeyMaker::with_taken(held.images.keys()).make(name, "image");
                        if let Some(image) = source.images.get(&element.key) {
                            held.images.insert(copy.clone(), image.clone());
                        }
                        copy
                    }
                    _ => {
                        let copy =
                            KeyMaker::with_taken(held.materials.keys()).make(name, "material");
                        if let Some(material) = source.materials.get(&element.key) {
                            let mut material = material.clone();
                            material.name_images_from(&from);
                            held.materials.insert(copy.clone(), material);
                        }
                        copy
                    }
                };
                copies.insert(element, ElementRef::owned(owner.clone(), copy));
            }
            visit::visit(self, &mut |site, reference| {
                if site.document.starts_with(&folder)
                    && let Reference::Element(held, element) = reference
                    && held == kind
                    && let Some(copy) = copies.get(element)
                {
                    *element = copy.clone();
                }
                true
            });
        }
        Ok(())
    }
}

fn move_key<V>(map: &mut BTreeMap<Key, V>, from: &Key, to: &Key) {
    if let Some(value) = map.remove(from) {
        map.insert(to.clone(), value);
    }
}

fn set_key<'k>(keys: impl Iterator<Item = &'k mut Key>, from: &Key, to: &Key) {
    for key in keys {
        if key == from {
            *key = to.clone();
        }
    }
}

/// Something inside a document that names something else.
#[derive(Debug)]
pub enum Mention<'a> {
    Element(ElementNames, &'a mut ElementRef),
    Part(&'a mut PartRef),
    Region(&'a mut Selection),
}

impl Document {
    /// Shows every reference to an element or a part, with the scope its `#key` is read in, so
    /// that it can be changed. What is named is not renamed.
    pub fn rewrite(&mut self, mut change: impl FnMut(&Scope, Mention<'_>)) {
        visit::visit(self, &mut |site, reference| {
            match reference {
                Reference::Part(part) => change(&site.home, Mention::Part(part)),
                Reference::Selection(selection) => {
                    change(&site.home, Mention::Region(selection));
                }
                Reference::Element(kind, element) => {
                    let names = match kind {
                        ElementKind::Bone => ElementNames::Bone,
                        ElementKind::Morph => ElementNames::Morph,
                        ElementKind::Material => ElementNames::Material,
                        ElementKind::Image => ElementNames::Image,
                        ElementKind::Region => ElementNames::Region,
                        ElementKind::Collider => ElementNames::Collider,
                        ElementKind::MmdBody => ElementNames::MmdBody,
                        ElementKind::Control if element.scope == Scope::Owner(Owner::Body) => {
                            ElementNames::Shape
                        }
                        ElementKind::Control => ElementNames::Morph,
                    };
                    change(&site.home, Mention::Element(names, element));
                }
                _ => {}
            }
            true
        });
    }

    /// Drops whatever names something that does not exist, and tells where that was. Faces keep
    /// their slots; a missing material becomes a plain one.
    pub fn drop_broken_references(&mut self) -> Vec<String> {
        let mut dropped = Vec::new();
        crate::store::prune(self, &mut dropped);
        dropped.sort_unstable();
        dropped.dedup();
        dropped
    }
}
