use rustc_hash::{FxHashMap, FxHashSet};

use crate::document::{Bone, Document};
use crate::key::Key;
use crate::reference::{ElementRef, Owner, PartRef, Scope, Selected, Selection};
use crate::visit::{ElementKind, Reference};

#[derive(Debug, Default)]
pub(crate) struct Index {
    elements: FxHashMap<ElementKind, FxHashSet<ElementRef>>,
    parts: FxHashSet<PartRef>,
    slots: FxHashSet<(PartRef, Key)>,
    expressions: FxHashSet<Key>,
    shapes: FxHashSet<Key>,
    outfits: FxHashSet<Key>,
    levels: FxHashSet<Key>,
    pub(crate) parents: FxHashMap<ElementRef, Option<ElementRef>>,
    pub(crate) required: FxHashMap<PartRef, FxHashSet<PartRef>>,
}

impl Index {
    pub(crate) fn new(document: &Document) -> Index {
        let mut index = Index::default();
        let body = Scope::Owner(Owner::Body);
        let skeleton = &document.body.skeleton;
        index.bones(&body, &skeleton.bones);
        index.add(
            ElementKind::Collider,
            &body,
            skeleton.colliders.iter().map(|collider| &collider.key),
        );
        index.expressions = document
            .body
            .expressions
            .iter()
            .map(|expression| expression.key.clone())
            .collect();
        index.shapes = document.body.definition.shapes.keys().cloned().collect();
        index.add(
            ElementKind::Control,
            &body,
            document.body.definition.shapes.keys(),
        );
        index.outfits = document.outfits.keys().cloned().collect();
        index.levels = document.info.levels.keys().cloned().collect();
        for owner in document.owners() {
            if let Some(materials) = document.materials_of(&owner) {
                let scope = Scope::Owner(owner);
                index.add(ElementKind::Material, &scope, materials.materials.keys());
                index.add(ElementKind::Image, &scope, materials.images.keys());
            }
        }
        for (place, part) in document.parts() {
            let scope = Scope::Part(place.clone());
            let definition = &part.definition;
            index.bones(&scope, &definition.bones);
            index.add(
                ElementKind::Collider,
                &scope,
                definition.colliders.iter().map(|collider| &collider.key),
            );
            for kind in [ElementKind::Morph, ElementKind::Control] {
                index.add(
                    kind,
                    &scope,
                    part.mesh.morphs.iter().map(|morph| &morph.key),
                );
            }
            index.add(ElementKind::Region, &scope, part.mesh.regions.keys());
            if let Some(mmd) = &definition.targets.mmd {
                index.add(
                    ElementKind::MmdBody,
                    &scope,
                    mmd.bodies.iter().map(|body| &body.key),
                );
            }
            index.slots.extend(
                definition
                    .materials
                    .iter()
                    .map(|slot| (place.clone(), slot.key.clone())),
            );
            index
                .required
                .insert(place.clone(), required(document, &place));
            index.parts.insert(place);
        }
        index
    }

    fn add<'k>(
        &mut self,
        kind: ElementKind,
        scope: &Scope,
        keys: impl IntoIterator<Item = &'k Key>,
    ) {
        self.elements
            .entry(kind)
            .or_default()
            .extend(keys.into_iter().map(|key| ElementRef {
                scope: scope.clone(),
                key: key.clone(),
            }));
    }

    fn bones(&mut self, scope: &Scope, bones: &[Bone]) {
        self.add(ElementKind::Bone, scope, bones.iter().map(|bone| &bone.key));
        for bone in bones {
            let place = ElementRef {
                scope: scope.clone(),
                key: bone.key.clone(),
            };
            let parent = bone.parent.as_ref().map(|parent| parent.resolved(scope));
            self.parents.insert(place, parent);
        }
    }

    pub(crate) fn holds(&self, kind: ElementKind, element: &ElementRef) -> bool {
        self.elements
            .get(&kind)
            .is_some_and(|elements| elements.contains(element))
    }

    fn holds_selection(&self, home: &Scope, selection: &Selection) -> bool {
        let region_exists = |part: &PartRef| {
            self.parts.contains(part)
                && selection.region.as_ref().is_none_or(|region| {
                    self.holds(ElementKind::Region, &part.element(region.clone()))
                })
        };
        match (&selection.selected, home) {
            (Selected::Part(part), _) | (Selected::Local, Scope::Part(part)) => region_exists(part),
            (Selected::Local, _) => false,
            (Selected::Slot(_), _) => true,
        }
    }

    pub(crate) fn resolves(&self, home: &Scope, reference: &Reference<'_>) -> bool {
        match reference {
            Reference::Element(kind, element) => self.holds(*kind, &element.resolved(home)),
            Reference::Part(part) => self.parts.contains(*part),
            Reference::Selection(selection) => self.holds_selection(home, selection),
            Reference::Expression(key) => self.expressions.contains(*key),
            Reference::Shape(key) => self.shapes.contains(*key),
            Reference::Outfit(key) => self.outfits.contains(*key),
            Reference::Level(key) => self.levels.contains(*key),
            Reference::Slot(part, key) => match (part, home) {
                (Some(part), _) => self.slots.contains(&((*part).clone(), (**key).clone())),
                (None, Scope::Part(part)) => self.slots.contains(&(part.clone(), (**key).clone())),
                (None, _) => false,
            },
        }
    }
}

fn required(document: &Document, part: &PartRef) -> FxHashSet<PartRef> {
    let mut required = FxHashSet::default();
    let mut waiting = vec![part.clone()];
    while let Some(part) = waiting.pop() {
        if let Some(held) = document.part(&part) {
            for next in &held.definition.requires {
                if required.insert(next.clone()) {
                    waiting.push(next.clone());
                }
            }
        }
    }
    required
}
