use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{Mat4, Quat};
use rikka_model_core::{HumanBone, Model, PartSlot, Transform, Warning};
use rikka_rk3d::{
    Bone, Document, ElementNames, ElementRef, Key, KeyMaker, Mention, MmdPart, ModelKind, Outfit,
    OutfitDefinition, Owner, PartDefinition, PartRef, Scope, Selected, Source,
};
use rustc_hash::FxHashMap;

use super::parts::layer;
use super::shared::{BodyFaces, connected_to, keep_faces};
use super::{Converted, FromModel, from_model};
use crate::error::{Error, Result};
use crate::skinning::{carried, follow, joint_bone};

const FAR_APART: f32 = 0.02;

/// What came of putting the clothes of a model on a body.
#[derive(Clone, Debug)]
pub struct Added {
    pub outfit: Key,
    /// What every bone of the clothes became, by its name in the model.
    pub bones: BTreeMap<String, ElementRef>,
    pub warnings: Vec<Warning>,
}

/// Puts the clothes of a model on the body of a document, as an outfit of its own. The clothes
/// follow the bones of the body that play the same part or have the same name; bones the body
/// lacks come along. Whatever the body of the document has too stays away. A model that shows the
/// same body brings everything else, such as ornaments in its hair, but never a second face or
/// hair; of others only what is known as clothes comes along. A model without clothes is taken
/// whole.
pub fn add_outfit(document: &mut Document, model: &Model, options: &FromModel) -> Result<Added> {
    let options = options.clone().kind(ModelKind::Character);
    let Converted {
        document: source,
        warnings,
    } = from_model(model, &options)?;
    let mut fitting = Fitting::new(document, source, &options.name, warnings);
    let outfit = fitting.outfit()?;
    let Fitting {
        key,
        bones,
        mut warnings,
        source,
        ..
    } = fitting;
    let mut result = document.clone();
    result.outfits.insert(key.clone(), outfit);
    for source in source.info.sources {
        let is_new = !result.info.sources.contains(&source);
        if is_new && matches!(source, Source::File { .. }) {
            result.info.sources.push(source);
        }
    }
    for dropped in result.drop_broken_references() {
        warnings.push(Warning::Unsupported(format!(
            "{dropped} depended on the body the clothes came with"
        )));
    }
    let report = result.validate();
    if !report.is_empty() {
        return Err(rikka_rk3d::Error::Invalid(report).into());
    }
    *document = result;
    Ok(Added {
        outfit: key,
        bones,
        warnings,
    })
}

struct Fitting<'d> {
    target: &'d Document,
    source: Document,
    name: String,
    key: Key,
    clothes: BTreeMap<PartRef, String>,
    matched: BTreeMap<ElementRef, ElementRef>,
    brought: BTreeMap<ElementRef, ElementRef>,
    bones: BTreeMap<String, ElementRef>,
    renamed: BTreeMap<(bool, ElementRef), Key>,
    required: BTreeSet<(PartRef, PartRef)>,
    warnings: Vec<Warning>,
}

struct Placed {
    bone: Bone,
    parent: Option<ElementRef>,
    world: Mat4,
}

fn placed(document: &Document) -> BTreeMap<ElementRef, Placed> {
    let body = Scope::Owner(Owner::Body);
    let mut held: BTreeMap<ElementRef, Placed> = BTreeMap::new();
    let parts = document.parts().flat_map(|(place, part)| {
        let home = Scope::Part(place);
        part.definition
            .bones
            .iter()
            .map(move |bone| (home.clone(), bone))
    });
    for (home, bone) in document
        .body
        .skeleton
        .bones
        .iter()
        .map(|bone| (body.clone(), bone))
        .chain(parts)
    {
        let place = ElementRef {
            scope: home.clone(),
            key: bone.key.clone(),
        };
        let placed = Placed {
            parent: bone.parent.as_ref().map(|parent| parent.resolved(&home)),
            world: Mat4::from_rotation_translation(bone.rotation, bone.translation),
            bone: bone.clone(),
        };
        held.insert(place, placed);
    }
    for place in order(&held) {
        let above = held[&place]
            .parent
            .as_ref()
            .and_then(|parent| held.get(parent))
            .map_or(Mat4::IDENTITY, |parent| parent.world);
        if let Some(bone) = held.get_mut(&place) {
            bone.world = above * bone.world;
        }
    }
    held
}

fn order(bones: &BTreeMap<ElementRef, Placed>) -> Vec<ElementRef> {
    let depth = |place: &ElementRef| {
        std::iter::successors(bones.get(place), |bone| bones.get(bone.parent.as_ref()?)).count()
    };
    let mut order: Vec<(usize, ElementRef)> = bones
        .keys()
        .map(|place| (depth(place), place.clone()))
        .collect();
    order.sort();
    order.into_iter().map(|(_, place)| place).collect()
}

impl<'d> Fitting<'d> {
    fn new(
        target: &'d Document,
        source: Document,
        name: &str,
        warnings: Vec<Warning>,
    ) -> Fitting<'d> {
        let body = Key::new(Owner::Body.as_str()).expect("the name is a key");
        let taken = target.outfits.keys().chain([&body]);
        Fitting {
            target,
            name: name.to_owned(),
            key: KeyMaker::with_taken(taken).make(name, "outfit"),
            source,
            clothes: BTreeMap::new(),
            matched: BTreeMap::new(),
            brought: BTreeMap::new(),
            bones: BTreeMap::new(),
            renamed: BTreeMap::new(),
            required: BTreeSet::new(),
            warnings,
        }
    }

    fn outfit(&mut self) -> Result<Outfit> {
        let (from, to) = (placed(&self.source), placed(self.target));
        self.match_bones(&from, &to);
        let moves = self.moves(&from, &to);
        let places: Vec<PartRef> = self.source.parts().map(|(place, _)| place).collect();
        for place in &places {
            if let Some(part) = self.source.part_mut(place) {
                let home = Scope::Part(place.clone());
                let attach = part.definition.attach.clone();
                follow(&mut part.mesh, &home, attach.as_ref(), |bone| {
                    moves.get(bone).copied()
                });
                if let Some(mmd) = &mut part.definition.targets.mmd {
                    carry_physics(mmd, &home, &moves);
                }
            }
        }
        self.pick_clothes(&places)?;
        let faces = |place: &PartRef| self.source.part(place).map(|part| part.mesh.face_count());
        let Some(main) = self
            .clothes
            .keys()
            .max_by_key(|place| faces(place))
            .cloned()
        else {
            return Err(Error::NoMesh);
        };
        let owner = Owner::Outfit(self.key.clone());
        let mut keys = KeyMaker::new();
        let places: BTreeMap<PartRef, PartRef> = self
            .clothes
            .iter()
            .map(|(place, name)| {
                let key = keys.make(name, "part");
                (place.clone(), PartRef::new(owner.clone(), key))
            })
            .collect();
        self.bring_bones(&main, &from, &to, &moves);
        self.rename(&places, &owner);

        let mut outfit = Outfit {
            definition: OutfitDefinition::new(self.name.clone()),
            ..Outfit::default()
        };
        for (old, new) in &places {
            let parts = match &old.owner {
                Owner::Body => Some(&self.source.body.parts),
                Owner::Outfit(key) => self.source.outfits.get(key).map(|outfit| &outfit.parts),
            };
            if let Some(part) = parts.and_then(|parts| parts.get(&old.part)) {
                outfit.parts.insert(new.part.clone(), part.clone());
                outfit.definition.wear.insert(new.clone());
            }
        }
        for (part, needed) in &self.required {
            if let Some(part) = outfit.parts.get_mut(&part.part) {
                Arc::make_mut(part)
                    .definition
                    .requires
                    .insert(needed.clone());
            }
        }
        self.bring_materials(&mut outfit);
        Ok(outfit)
    }

    fn pick_clothes(&mut self, places: &[PartRef]) -> Result<()> {
        let held = BodyFaces::of(self.target);
        let shared: Vec<Vec<bool>> = places
            .iter()
            .filter_map(|place| self.source.part(place))
            .map(|part| held.shared(&part.mesh))
            .collect();
        let slot = |place: &PartRef| self.source.part(place).map(|part| part.definition.slot);
        let is_figure = |place: &PartRef| slot(place).is_some_and(PartSlot::is_figure);
        let is_garment = |place: &PartRef| slot(place).is_some_and(PartSlot::is_garment);
        let has_garments = places.iter().any(is_garment);
        let is_mostly =
            |shared: &[bool]| shared.iter().filter(|shared| **shared).count() * 2 >= shared.len();
        let is_same_body = places
            .iter()
            .zip(&shared)
            .any(|(place, shared)| is_figure(place) && is_mostly(shared));
        let mut coming: Vec<(&PartRef, Vec<bool>, bool)> = Vec::new();
        for (place, shared) in places.iter().zip(shared) {
            let is_figure = is_figure(place);
            let comes = match is_figure {
                true => is_mostly(&shared),
                false => is_same_body || is_garment(place),
            };
            if comes {
                coming.push((place, shared, is_figure));
            } else if is_same_body {
                self.warnings.push(Warning::Unsupported(format!(
                    "\"{}\" is not like the body's own and was left out",
                    place.part
                )));
            }
        }
        for (place, shared, is_figure) in coming {
            let Some(part) = self.source.part(place) else {
                continue;
            };
            let stays = match is_figure {
                true => connected_to(&part.mesh, &shared),
                false => shared,
            };
            if !stays.contains(&false) {
                continue;
            }
            let Some(part) = self.source.part_mut(place) else {
                continue;
            };
            if stays.contains(&true) {
                let keeps: Vec<bool> = stays.iter().map(|stays| !stays).collect();
                keep_faces(part, &keeps);
            }
            let name = match is_figure {
                true => {
                    let home = Scope::Part(place.clone());
                    let is_new =
                        |bone: &ElementRef| !self.matched.contains_key(&bone.resolved(&home));
                    part.definition = ornaments(part.definition.clone(), is_new);
                    part.definition.slot.id()
                }
                false => place.part.as_str(),
            };
            self.clothes.insert(place.clone(), name.to_owned());
        }
        if self.clothes.is_empty() {
            if is_same_body || has_garments {
                return Err(Error::NothingNew);
            }
            let whole = places.iter();
            self.clothes = whole
                .map(|place| (place.clone(), place.part.to_string()))
                .collect();
        }
        Ok(())
    }

    fn match_bones(
        &mut self,
        from: &BTreeMap<ElementRef, Placed>,
        to: &BTreeMap<ElementRef, Placed>,
    ) {
        let known = &self.target.body.skeleton.bones;
        let mut by_human: FxHashMap<HumanBone, &Key> = FxHashMap::default();
        let mut by_name: FxHashMap<&str, &Key> = FxHashMap::default();
        for bone in known {
            if let Some(human) = bone.human {
                by_human.insert(human, &bone.key);
            }
            by_name.entry(&bone.name).or_insert(&bone.key);
        }
        for bone in &self.source.body.skeleton.bones {
            let found = match bone.human {
                Some(human) => by_human.get(&human),
                None => by_name.get(bone.name.as_str()),
            };
            if let Some(found) = found {
                let target = ElementRef::body((*found).clone());
                self.bones.insert(bone.name.clone(), target.clone());
                self.matched
                    .insert(ElementRef::body(bone.key.clone()), target);
            }
        }
        let mut hanging: BTreeMap<(&str, &ElementRef), &ElementRef> = BTreeMap::new();
        for (place, held) in to {
            if let (Scope::Part(part), Some(parent)) = (&place.scope, &held.parent)
                && part.owner == Owner::Body
            {
                hanging.insert((&held.bone.name, parent), place);
            }
        }
        for place in order(from) {
            let held = &from[&place];
            let parent = held.parent.as_ref();
            let found = parent
                .filter(|_| !self.matched.contains_key(&place))
                .and_then(|parent| self.matched.get(parent))
                .and_then(|parent| hanging.get(&(held.bone.name.as_str(), parent)))
                .filter(|found| {
                    let known = to[**found].bone.translation;
                    known.distance(held.bone.translation) <= FAR_APART
                });
            if let Some(found) = found {
                let target = (*found).clone();
                self.bones.insert(held.bone.name.clone(), target.clone());
                self.matched.insert(place, target);
            }
        }
    }

    fn moves(
        &mut self,
        from: &BTreeMap<ElementRef, Placed>,
        to: &BTreeMap<ElementRef, Placed>,
    ) -> BTreeMap<ElementRef, Mat4> {
        let at = |bones: &BTreeMap<ElementRef, Placed>, place: &ElementRef| {
            bones.get(place).map(|bone| bone.world.w_axis.truncate())
        };
        let mut farthest = (0.0, String::new());
        let mut moves: BTreeMap<ElementRef, Mat4> = BTreeMap::new();
        for place in order(from) {
            let above = from[&place]
                .parent
                .as_ref()
                .and_then(|parent| moves.get(parent))
                .copied()
                .unwrap_or(Mat4::IDENTITY);
            let target = self.matched.get(&place);
            let Some((start, end)) =
                target.and_then(|target| Some((at(from, &place)?, at(to, target)?)))
            else {
                moves.insert(place, above);
                continue;
            };
            let toward = from
                .iter()
                .filter(|(_, bone)| bone.parent.as_ref() == Some(&place))
                .filter_map(|(child, _)| {
                    let goal = at(to, self.matched.get(child)?)?;
                    let (old, new) = (at(from, child)? - start, goal - end);
                    Some((old.try_normalize()?, new.try_normalize()?, old.length()))
                })
                .max_by(|(_, _, one), (_, _, other)| one.total_cmp(other));
            let turn = match toward {
                Some((old, new, _)) => Quat::from_rotation_arc(old, new),
                None => Transform::from_matrix(above).rotation,
            };
            if start.distance(end) > farthest.0 {
                farthest = (start.distance(end), place.key.to_string());
            }
            let moved = Mat4::from_translation(end)
                * Mat4::from_quat(turn)
                * Mat4::from_translation(-start);
            moves.insert(place, moved);
        }
        let (distance, bone) = farthest;
        if distance > FAR_APART {
            self.warnings.push(Warning::Repaired(format!(
                "the clothes were made for another body, up to {distance:.3} m apart at \"{bone}\""
            )));
        }
        moves
    }

    fn bring_bones(
        &mut self,
        main: &PartRef,
        from: &BTreeMap<ElementRef, Placed>,
        to: &BTreeMap<ElementRef, Placed>,
        moves: &BTreeMap<ElementRef, Mat4>,
    ) {
        let world = |place: &ElementRef| match self.matched.get(place) {
            Some(target) => to[target].world,
            None => moves[place] * from[place].world,
        };
        let refit = |place: &ElementRef| -> Bone {
            let held = &from[place];
            let above = held
                .parent
                .as_ref()
                .filter(|parent| from.contains_key(parent))
                .map_or(Mat4::IDENTITY, world);
            let local = Transform::from_matrix(above.inverse() * world(place));
            Bone {
                translation: local.translation,
                rotation: local.rotation,
                human: None,
                ..held.bone.clone()
            }
        };
        let is_needed = self.needed(from);
        let mut brought: Vec<(ElementRef, Bone)> = Vec::new();
        for place in order(from) {
            let is_left = match &place.scope {
                Scope::Part(part) => !self.clothes.contains_key(part),
                Scope::Owner(_) | Scope::Local => true,
            };
            if is_left && !self.matched.contains_key(&place) && is_needed.contains(&place) {
                brought.push((place.clone(), refit(&place)));
            }
        }
        let refitted: BTreeMap<ElementRef, Bone> = from
            .keys()
            .filter(|place| matches!(place.scope, Scope::Part(_)))
            .map(|place| (place.clone(), refit(place)))
            .collect();
        let swung = self.swung_by_body();
        let places: Vec<PartRef> = self.source.parts().map(|(place, _)| place).collect();
        for place in places {
            if let Some(part) = self.source.part_mut(&place) {
                let home = Scope::Part(place.clone());
                let known = |bone: &ElementRef| self.matched.get(&bone.resolved(&home));
                part.definition
                    .bones
                    .retain(|bone| known(&place.element(bone.key.clone())).is_none());
                part.definition.swings.retain(|swing| {
                    let mut joints = swing.joints.iter();
                    joints.any(|joint| known(&joint.bone).is_none_or(|bone| !swung.contains(bone)))
                });
                for bone in &mut part.definition.bones {
                    if let Some(new) = refitted.get(&place.element(bone.key.clone())) {
                        *bone = new.clone();
                    }
                }
            }
        }
        let Some(part) = self.source.part_mut(main) else {
            return;
        };
        let held = &mut part.definition.bones;
        let mut keys = KeyMaker::with_taken(held.iter().map(|bone| &bone.key));
        let mut added = Vec::new();
        for (old, mut bone) in brought {
            bone.key = keys.make(bone.key.as_str(), "bone");
            let new = main.element(bone.key.clone());
            self.bones.insert(bone.name.clone(), new.clone());
            if let Some(parent) = &mut bone.parent {
                *parent = parent.resolved(&old.scope);
            }
            self.brought.insert(old, new);
            added.push(bone);
        }
        added.append(held);
        *held = added;
        self.source.body.skeleton.bones.clear();
    }

    fn swung_by_body(&self) -> BTreeSet<ElementRef> {
        let mut swung = BTreeSet::new();
        for (place, part) in self.target.parts() {
            if place.owner != Owner::Body {
                continue;
            }
            let home = Scope::Part(place);
            let joints = part
                .definition
                .swings
                .iter()
                .flat_map(|swing| &swing.joints);
            swung.extend(joints.map(|joint| joint.bone.resolved(&home)));
        }
        swung
    }

    fn needed(&self, from: &BTreeMap<ElementRef, Placed>) -> BTreeSet<ElementRef> {
        let mut needed = BTreeSet::new();
        for place in self.clothes.keys() {
            let Some(part) = self.source.part(place) else {
                continue;
            };
            let home = Scope::Part(place.clone());
            let definition = &part.definition;
            let mentioned = part
                .mesh
                .weights
                .iter()
                .flat_map(|weights| &weights.joints)
                .chain(&definition.attach)
                .chain(
                    definition
                        .bones
                        .iter()
                        .filter_map(|bone| bone.parent.as_ref()),
                )
                .chain(
                    definition
                        .swings
                        .iter()
                        .flat_map(|swing| swing.joints.iter().map(|joint| &joint.bone)),
                );
            for bone in mentioned {
                let mut next = Some(bone.resolved(&home));
                while let Some(place) = next
                    && !self.matched.contains_key(&place)
                    && needed.insert(place.clone())
                {
                    next = from.get(&place).and_then(|bone| bone.parent.clone());
                }
            }
        }
        needed
    }

    fn rename(&mut self, places: &BTreeMap<PartRef, PartRef>, owner: &Owner) {
        let mut materials = KeyMaker::new();
        let mut images = KeyMaker::new();
        let mut renamed: BTreeMap<(bool, ElementRef), Key> = BTreeMap::new();
        let mut required = BTreeSet::new();
        let (matched, brought) = (&self.matched, &self.brought);
        let part = |part: &mut PartRef| {
            if let Some(new) = places.get(part) {
                *part = new.clone();
            }
        };
        self.source.rewrite(|home, mention| match mention {
            Mention::Part(held) => part(held),
            Mention::Region(selection) => {
                if let Selected::Part(held) = &mut selection.selected {
                    part(held);
                }
            }
            Mention::Element(ElementNames::Bone, element) => {
                let place = element.resolved(home);
                if let Some(new) = matched.get(&place) {
                    *element = new.clone();
                    if let (Scope::Part(home), Scope::Part(held)) = (home, &new.scope)
                        && let Some(home) = places.get(home)
                    {
                        required.insert((home.clone(), held.clone()));
                    }
                    return;
                }
                if let Some(new) = brought.get(&place) {
                    *element = match new.scope == *home {
                        true => ElementRef::local(new.key.clone()),
                        false => new.clone(),
                    };
                }
                if let Scope::Part(held) = &mut element.scope {
                    part(held);
                    if let Scope::Part(home) = home
                        && let Some(home) = places.get(home)
                        && home != held
                    {
                        required.insert((home.clone(), held.clone()));
                    }
                }
            }
            Mention::Element(names @ (ElementNames::Material | ElementNames::Image), element) => {
                let place = element.resolved(home);
                let is_image = names == ElementNames::Image;
                let key =
                    renamed
                        .entry((is_image, place.clone()))
                        .or_insert_with(|| match is_image {
                            true => images.make(place.key.as_str(), "image"),
                            false => materials.make(place.key.as_str(), "material"),
                        });
                *element = ElementRef::owned(owner.clone(), key.clone());
            }
            Mention::Element(_, element) => {
                if let Scope::Part(held) = &mut element.scope {
                    part(held);
                }
            }
        });
        self.renamed = renamed;
        self.required = required;
    }

    fn bring_materials(&self, outfit: &mut Outfit) {
        let shown: BTreeSet<&Key> = outfit
            .parts
            .values()
            .flat_map(|part| part.definition.materials.iter())
            .map(|slot| &slot.material.key)
            .collect();
        let held = |place: &ElementRef| match &place.scope {
            Scope::Owner(owner) => self.source.materials_of(owner),
            _ => None,
        };
        for ((is_image, place), key) in &self.renamed {
            if !is_image
                && shown.contains(key)
                && let Some(material) = held(place).and_then(|held| held.materials.get(&place.key))
            {
                outfit
                    .materials
                    .materials
                    .insert(key.clone(), material.clone());
            }
        }
        let read: BTreeSet<Key> = outfit
            .materials
            .materials
            .values()
            .flat_map(|material| material.images())
            .map(|image| image.key.clone())
            .collect();
        for ((is_image, place), key) in &self.renamed {
            if *is_image
                && read.contains(key)
                && let Some(image) = held(place).and_then(|held| held.images.get(&place.key))
            {
                outfit.materials.images.insert(key.clone(), image.clone());
            }
        }
    }
}

fn ornaments(figure: PartDefinition, is_new: impl Fn(&ElementRef) -> bool) -> PartDefinition {
    let PartDefinition {
        attach,
        materials,
        bones,
        mut swings,
        mut constraints,
        ..
    } = figure;
    swings.retain(|swing| swing.joints.iter().any(|joint| is_new(&joint.bone)));
    constraints.retain(|constraint| is_new(&constraint.bone));
    let slot = PartSlot::Accessories;
    PartDefinition {
        layer: layer(slot),
        attach,
        materials,
        bones,
        swings,
        constraints,
        ..PartDefinition::new("Accessories", slot)
    }
}

fn carry_physics(mmd: &mut MmdPart, home: &Scope, moves: &BTreeMap<ElementRef, Mat4>) {
    let of = |bone: Option<&ElementRef>| {
        bone.and_then(|bone| moves.get(&bone.resolved(home)).copied())
            .unwrap_or(Mat4::IDENTITY)
    };
    let of_joints: Vec<Mat4> = mmd
        .joints
        .iter()
        .map(|joint| of(joint_bone(mmd, joint)))
        .collect();
    for (joint, moved) in mmd.joints.iter_mut().zip(of_joints) {
        (joint.position, joint.rotation) = carried(moved, joint.position, joint.rotation);
    }
    for body in &mut mmd.bodies {
        let moved = of(body.bone.as_ref());
        (body.position, body.rotation) = carried(moved, body.position, body.rotation);
    }
}
