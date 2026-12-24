use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::Vec4;

use crate::document::{
    AnimationTarget, Bone, Collider, ColliderUse, Constraint, DisplayItem, Document, EngineShape,
    Expression, Material, MmdPart, MmdTail, MmdToon, Overlap, PaintNode, Part, Rule, Swing,
    TextureUse, WorldUp,
};
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::{ElementRef, Owner, PartRef, Scope, Selection};
use crate::store::layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ElementKind {
    Bone,
    Morph,
    Material,
    Image,
    Region,
    Collider,
    MmdBody,
    Control,
}

#[derive(Debug)]
pub(crate) enum Reference<'a> {
    Element(ElementKind, &'a mut ElementRef),
    Part(&'a mut PartRef),
    Selection(&'a mut Selection),
    Expression(&'a mut Key),
    Shape(&'a mut Key),
    Outfit(&'a mut Key),
    Level(&'a mut Key),
    Slot(Option<&'a PartRef>, &'a mut Key),
}

#[derive(Clone, Debug)]
pub(crate) struct Site {
    pub(crate) document: String,
    pub(crate) subject: String,
    pub(crate) home: Scope,
}

pub(crate) type Visitor<'a> = dyn FnMut(&Site, Reference<'_>) -> bool + 'a;

struct Walk<'v, 'f> {
    visitor: &'v mut Visitor<'f>,
    site: Site,
}

pub(crate) fn visit(document: &mut Document, visitor: &mut Visitor<'_>) {
    let body = Scope::Owner(Owner::Body);
    let mut walk = Walk {
        visitor,
        site: Site {
            document: layout::MODEL.to_owned(),
            subject: String::new(),
            home: body.clone(),
        },
    };
    walk.optional(&mut document.info.default_outfit, |walk, outfit| {
        walk.see(Reference::Outfit(outfit))
    });
    walk.enter(layout::POSES, body.clone());
    for (key, pose) in &mut document.poses {
        walk.at(key);
        walk.keyed(&mut pose.bones, ElementKind::Bone);
        walk.map(&mut pose.shapes, |walk, shape, _| {
            walk.see(Reference::Shape(shape))
        });
        walk.map(&mut pose.expressions, |walk, expression, _| {
            walk.see(Reference::Expression(expression))
        });
    }
    for (key, animation) in &mut document.animations {
        walk.enter(&layout::animation(key), body.clone());
        animation
            .channels
            .retain_mut(|channel| match &mut channel.target {
                AnimationTarget::Translation { bone }
                | AnimationTarget::Rotation { bone }
                | AnimationTarget::Scale { bone } => walk.element(ElementKind::Bone, bone),
                AnimationTarget::Morph { morph } => walk.element(ElementKind::Morph, morph),
                AnimationTarget::Expression { expression } => {
                    walk.see(Reference::Expression(expression))
                }
                AnimationTarget::Visibility { part } => walk.see(Reference::Part(part)),
                AnimationTarget::Number { .. } => true,
            });
    }
    walk.targets(document);
    walk.body(document);
    for (key, outfit) in &mut document.outfits {
        let owner = Owner::Outfit(key.clone());
        walk.outfit(key, &mut outfit.definition);
        walk.materials(&owner, &mut outfit.materials.materials);
        walk.parts(&owner, &mut outfit.parts);
    }
}

impl Walk<'_, '_> {
    fn enter(&mut self, document: &str, home: Scope) {
        self.site.document = document.to_owned();
        self.site.home = home;
        self.site.subject.clear();
    }

    fn at(&mut self, subject: &impl ToString) {
        self.site.subject = subject.to_string();
    }

    fn see(&mut self, reference: Reference<'_>) -> bool {
        (self.visitor)(&self.site, reference)
    }

    fn element(&mut self, kind: ElementKind, element: &mut ElementRef) -> bool {
        self.see(Reference::Element(kind, element))
    }

    fn optional<T>(
        &mut self,
        value: &mut Option<T>,
        mut keeps: impl FnMut(&mut Self, &mut T) -> bool,
    ) {
        if let Some(held) = value
            && !keeps(self, held)
        {
            *value = None;
        }
    }

    fn set<T: Ord>(
        &mut self,
        set: &mut BTreeSet<T>,
        mut keeps: impl FnMut(&mut Self, &mut T) -> bool,
    ) {
        *set = std::mem::take(set)
            .into_iter()
            .filter_map(|mut item| keeps(self, &mut item).then_some(item))
            .collect();
    }

    fn map<K: Ord, V>(
        &mut self,
        map: &mut BTreeMap<K, V>,
        mut keeps: impl FnMut(&mut Self, &mut K, &mut V) -> bool,
    ) {
        *map = std::mem::take(map)
            .into_iter()
            .filter_map(|(mut key, mut value)| {
                keeps(self, &mut key, &mut value).then_some((key, value))
            })
            .collect();
    }

    fn keyed<V>(&mut self, map: &mut BTreeMap<ElementRef, V>, kind: ElementKind) {
        self.map(map, |walk, element, _| walk.element(kind, element));
    }

    fn elements(&mut self, list: &mut Vec<ElementRef>, kind: ElementKind) {
        list.retain_mut(|element| self.element(kind, element));
    }

    fn overlaps(&mut self, overlaps: &mut Vec<Overlap>) {
        overlaps.retain_mut(|overlap| {
            self.see(Reference::Selection(&mut overlap.region))
                & self.see(Reference::Selection(&mut overlap.against))
        });
    }

    fn body(&mut self, document: &mut Document) {
        let home = Scope::Owner(Owner::Body);
        let body = &mut document.body;
        self.enter(layout::BODY, home.clone());
        self.set(&mut body.definition.wear, |walk, part| {
            walk.see(Reference::Part(part))
        });
        for (key, shape) in &mut body.definition.shapes {
            self.at(key);
            shape
                .morphs
                .retain_mut(|bind| self.element(ElementKind::Morph, &mut bind.morph));
            shape
                .bones
                .retain_mut(|bind| self.element(ElementKind::Bone, &mut bind.bone));
        }
        self.enter(layout::SKELETON, home.clone());
        self.bones(&mut body.skeleton.bones);
        self.constraints(&mut body.skeleton.constraints);
        self.colliders(&mut body.skeleton.colliders);
        self.enter(layout::EXPRESSIONS, home);
        for expression in &mut body.expressions {
            self.expression(expression);
        }
        self.materials(&Owner::Body, &mut body.materials.materials);
        self.parts(&Owner::Body, &mut body.parts);
    }

    fn outfit(&mut self, key: &Key, outfit: &mut crate::document::OutfitDefinition) {
        self.enter(
            &layout::outfit(key),
            Scope::Owner(Owner::Outfit(key.clone())),
        );
        self.optional(&mut outfit.extends, |walk, parent| {
            walk.see(Reference::Outfit(parent))
        });
        self.map(&mut outfit.replace, |walk, old, new| {
            walk.see(Reference::Part(old)) & walk.see(Reference::Part(new))
        });
        for parts in [&mut outfit.remove, &mut outfit.wear, &mut outfit.optional] {
            self.set(parts, |walk, part| walk.see(Reference::Part(part)));
        }
        self.map(&mut outfit.materials, |walk, slot, material| {
            let Scope::Part(part) = &mut slot.scope else {
                return false;
            };
            let named = part.clone();
            walk.see(Reference::Slot(Some(&named), &mut slot.key))
                & walk.see(Reference::Part(part))
                & walk.element(ElementKind::Material, material)
        });
        self.keyed(&mut outfit.morphs, ElementKind::Morph);
        self.map(&mut outfit.body, |walk, shape, _| {
            walk.see(Reference::Shape(shape))
        });
        self.overlaps(&mut outfit.overlaps);
    }

    fn bones(&mut self, bones: &mut [Bone]) {
        for bone in bones {
            self.at(&bone.key);
            self.optional(&mut bone.parent, |walk, parent| {
                walk.element(ElementKind::Bone, parent)
            });
        }
    }

    fn constraints(&mut self, constraints: &mut Vec<Constraint>) {
        constraints.retain_mut(|constraint| {
            self.at(&constraint.key);
            self.element(ElementKind::Bone, &mut constraint.bone) & self.rule(&mut constraint.rule)
        });
    }

    fn rule(&mut self, rule: &mut Rule) -> bool {
        let bone = ElementKind::Bone;
        match rule {
            Rule::Position { sources, .. }
            | Rule::Rotation { sources, .. }
            | Rule::Scale { sources, .. } => {
                sources.retain_mut(|source| self.element(bone, &mut source.bone));
                !sources.is_empty()
            }
            Rule::Parent { sources, .. } => {
                sources.retain_mut(|source| self.element(bone, &mut source.bone));
                !sources.is_empty()
            }
            Rule::Aim {
                sources, world_up, ..
            } => {
                sources.retain_mut(|source| self.element(bone, &mut source.bone));
                if let WorldUp::Bone { bone: up } | WorldUp::BoneAxis { bone: up, .. } = world_up
                    && !self.element(bone, up)
                {
                    *world_up = WorldUp::Scene;
                }
                !sources.is_empty()
            }
            Rule::LookAt { sources, up, .. } => {
                sources.retain_mut(|source| self.element(bone, &mut source.bone));
                self.optional(up, |walk, up| walk.element(bone, up));
                !sources.is_empty()
            }
            Rule::Roll { source, .. } | Rule::Grant { source, .. } => self.element(bone, source),
            Rule::Ik { goal, links, .. } => {
                links.retain_mut(|link| self.element(bone, &mut link.bone));
                self.element(bone, goal)
            }
        }
    }

    fn colliders(&mut self, colliders: &mut Vec<Collider>) {
        colliders.retain_mut(|collider| {
            self.at(&collider.key);
            self.element(ElementKind::Bone, &mut collider.bone)
        });
    }

    fn expression(&mut self, expression: &mut Expression) {
        self.at(&expression.key);
        expression
            .morphs
            .retain_mut(|bind| self.element(ElementKind::Morph, &mut bind.morph));
        expression
            .materials
            .retain_mut(|bind| match &mut bind.material {
                Some(material) => self.element(ElementKind::Material, material),
                None => true,
            });
        expression
            .textures
            .retain_mut(|bind| self.element(ElementKind::Material, &mut bind.material));
        expression
            .bones
            .retain_mut(|bind| self.element(ElementKind::Bone, &mut bind.bone));
        expression
            .expressions
            .retain_mut(|bind| self.see(Reference::Expression(&mut bind.expression)));
        if let Some(mmd) = &mut expression.mmd {
            mmd.flips
                .retain_mut(|bind| self.see(Reference::Expression(&mut bind.expression)));
            mmd.impulses
                .retain_mut(|impulse| self.element(ElementKind::MmdBody, &mut impulse.body));
        }
    }

    fn materials(&mut self, owner: &Owner, materials: &mut BTreeMap<Key, Material>) {
        self.enter(&layout::materials(owner), Scope::Owner(owner.clone()));
        for (key, material) in materials {
            self.at(key);
            let image = ElementKind::Image;
            material
                .textures
                .retain(|_, texture: &mut TextureUse| self.element(image, &mut texture.image));
            for node in material
                .paint
                .iter_mut()
                .flat_map(|paint| paint.nodes.values_mut())
            {
                self.paint(node);
            }
            if let Some(liltoon) = &mut material.targets.liltoon {
                liltoon
                    .textures
                    .retain(|_, texture| self.element(image, &mut texture.image));
            }
            if let Some(mmd) = &mut material.targets.mmd {
                self.optional(&mut mmd.texture, |walk, texture| {
                    walk.element(image, texture)
                });
                self.optional(&mut mmd.sphere, |walk, sphere| walk.element(image, sphere));
                if let MmdToon::Texture { image: toon } = &mut mmd.toon
                    && !self.element(image, toon)
                {
                    mmd.toon = MmdToon::None;
                }
            }
        }
    }

    fn paint(&mut self, node: &mut PaintNode) {
        let is_lost = node
            .image_mut()
            .is_some_and(|image| !self.element(ElementKind::Image, image));
        if is_lost {
            *node = PaintNode::Color { color: Vec4::ZERO };
        }
    }

    fn parts(&mut self, owner: &Owner, parts: &mut BTreeMap<Key, Arc<Part>>) {
        for (key, part) in parts {
            let place = PartRef::new(owner.clone(), key.clone());
            self.enter(&layout::part(&place), Scope::Part(place.clone()));
            self.part(Arc::make_mut(part));
        }
    }

    fn part(&mut self, part: &mut Part) {
        let definition = &mut part.definition;
        self.optional(&mut definition.attach, |walk, bone| {
            walk.element(ElementKind::Bone, bone)
        });
        self.set(&mut definition.requires, |walk, part| {
            walk.see(Reference::Part(part))
        });
        for slot in &mut definition.materials {
            self.at(&slot.key);
            self.element(ElementKind::Material, &mut slot.material);
        }
        self.bones(&mut definition.bones);
        self.constraints(&mut definition.constraints);
        self.at(&"covers");
        self.set(&mut definition.covers.hide, |walk, region| {
            walk.see(Reference::Selection(region))
        });
        self.keyed(&mut definition.covers.morphs, ElementKind::Morph);
        self.at(&"follows");
        self.map(&mut definition.follows, |walk, morph, source| {
            walk.element(ElementKind::Morph, morph) & walk.element(ElementKind::Control, source)
        });
        definition.swings.retain_mut(|swing| self.swing(swing));
        self.colliders(&mut definition.colliders);
        definition.contacts.retain_mut(|contact| {
            self.at(&contact.key);
            self.element(ElementKind::Bone, &mut contact.bone)
        });
        self.at(&"overlaps");
        self.overlaps(&mut definition.overlaps);
        self.at(&"expect");
        let expect = &mut definition.expect;
        for regions in [&mut expect.openings, &mut expect.rigid] {
            self.set(regions, |walk, region| {
                walk.element(ElementKind::Region, region)
            });
        }
        expect.self_intersection.retain_mut(|[one, other]| {
            self.element(ElementKind::Region, one) & self.element(ElementKind::Region, other)
        });
        self.set(&mut expect.allowed_bones, |walk, bone| {
            walk.element(ElementKind::Bone, bone)
        });
        if let Some(symmetry) = &mut expect.symmetry {
            self.set(&mut symmetry.except, |walk, region| {
                walk.element(ElementKind::Region, region)
            });
        }
        self.map(&mut expect.level_max_triangles, |walk, level, _| {
            walk.see(Reference::Level(level))
        });
        if let Some(mmd) = &mut definition.targets.mmd {
            self.mmd_part(mmd);
        }
        self.at(&"mesh");
        self.mesh(&mut part.mesh);
        if let Some(construction) = &mut part.construction {
            self.at(&"cage");
            self.mesh(&mut construction.cage);
            construction.modifiers.retain_mut(|modifier| {
                self.at(&modifier.key);
                match modifier.operation.part_mut() {
                    Some(part) => self.see(Reference::Part(part)),
                    None => true,
                }
            });
        }
        self.map(&mut part.levels, |walk, level, mesh| {
            walk.at(level);
            let keeps = walk.see(Reference::Level(level));
            walk.mesh(mesh);
            keeps
        });
    }

    fn swing(&mut self, swing: &mut Swing) -> bool {
        self.at(&swing.key);
        swing
            .joints
            .retain_mut(|joint| self.element(ElementKind::Bone, &mut joint.bone));
        self.elements(&mut swing.colliders, ElementKind::Collider);
        if let Some(vrm) = &mut swing.vrm {
            self.optional(&mut vrm.center, |walk, center| {
                walk.element(ElementKind::Bone, center)
            });
        }
        if let Some(physbone) = &mut swing.physbone {
            self.set(&mut physbone.ignored, |walk, bone| {
                walk.element(ElementKind::Bone, bone)
            });
        }
        !swing.joints.is_empty()
    }

    fn mmd_part(&mut self, mmd: &mut MmdPart) {
        for body in &mut mmd.bodies {
            self.at(&body.key);
            self.optional(&mut body.bone, |walk, bone| {
                walk.element(ElementKind::Bone, bone)
            });
        }
        for joint in &mut mmd.joints {
            self.at(&joint.key);
            for body in [&mut joint.first, &mut joint.second] {
                self.optional(body, |walk, body| walk.element(ElementKind::MmdBody, body));
            }
        }
        for soft_body in &mut mmd.soft_bodies {
            self.at(&soft_body.key);
            self.optional(&mut soft_body.material, |walk, slot| {
                walk.see(Reference::Slot(None, slot))
            });
            soft_body
                .anchors
                .retain_mut(|anchor| self.element(ElementKind::MmdBody, &mut anchor.body));
        }
    }

    fn mesh(&mut self, mesh: &mut Mesh) {
        let Some(weights) = &mut mesh.weights else {
            return;
        };
        let kept: Vec<bool> = weights
            .joints
            .iter_mut()
            .map(|joint| self.element(ElementKind::Bone, joint))
            .collect();
        if kept.contains(&false) {
            weights.retain_joints(&kept);
        }
    }

    fn targets(&mut self, document: &mut Document) {
        let home = Scope::Owner(Owner::Body);
        let targets = &mut document.targets;
        if let Some(vrchat) = &mut targets.vrchat {
            self.enter(layout::VRCHAT, home.clone());
            if let Some(eyelids) = vrchat.eyes.as_mut().and_then(|eyes| eyes.eyelids.as_mut()) {
                for morph in [
                    &mut eyelids.blink,
                    &mut eyelids.looking_up,
                    &mut eyelids.looking_down,
                ] {
                    self.optional(morph, |walk, morph| walk.element(ElementKind::Morph, morph));
                }
            }
            vrchat.colliders.0.retain(|_, collider| match collider {
                ColliderUse::Custom { bone, .. } => self.element(ElementKind::Bone, bone),
                ColliderUse::Automatic | ColliderUse::Disabled => true,
            });
            self.optional(&mut vrchat.menu, |walk, menu| {
                menu.outfits
                    .retain_mut(|outfit| walk.see(Reference::Outfit(outfit)));
                walk.see(Reference::Outfit(&mut menu.first))
            });
        }
        if let Some(vrm) = &mut targets.vrm {
            self.enter(layout::VRM, home.clone());
            self.optional(&mut vrm.meta.thumbnail, |walk, image| {
                walk.element(ElementKind::Image, image)
            });
            self.map(&mut vrm.first_person, |walk, part, _| {
                walk.see(Reference::Part(part))
            });
            if let Some(legacy) = &mut vrm.legacy {
                self.optional(&mut legacy.first_person_bone, |walk, bone| {
                    walk.element(ElementKind::Bone, bone)
                });
                legacy.expressions.retain_mut(|expression| {
                    expression.material_values.retain_mut(|value| {
                        self.element(ElementKind::Material, &mut value.material)
                    });
                    self.see(Reference::Expression(&mut expression.expression))
                });
            }
        }
        if let Some(mmd) = &mut targets.mmd {
            self.enter(layout::MMD, home.clone());
            mmd.bones.retain_mut(|bone| {
                if let MmdTail::Bone { bone: tail } = &mut bone.tail
                    && !self.element(ElementKind::Bone, tail)
                {
                    bone.tail = MmdTail::None;
                }
                self.element(ElementKind::Bone, &mut bone.bone)
            });
            for frame in &mut mmd.frames {
                frame.items.retain_mut(|item| match item {
                    DisplayItem::Bone { bone } => self.element(ElementKind::Bone, bone),
                    DisplayItem::Expression { expression } => {
                        self.see(Reference::Expression(expression))
                    }
                });
            }
            mmd.materials.retain_mut(|slot| {
                let part = slot.part.clone();
                self.see(Reference::Slot(Some(&part), &mut slot.material))
                    & self.see(Reference::Part(&mut slot.part))
            });
        }
        if let Some(engine) = &mut targets.engine {
            self.enter(layout::ENGINE, home);
            self.map(&mut engine.level_heights, |walk, level, _| {
                walk.see(Reference::Level(level))
            });
            engine.collisions.retain_mut(|collision| {
                self.at(&collision.key);
                self.optional(&mut collision.bone, |walk, bone| {
                    walk.element(ElementKind::Bone, bone)
                });
                match &mut collision.shape {
                    EngineShape::Hull { part } => self.see(Reference::Part(part)),
                    _ => true,
                }
            });
        }
    }
}
