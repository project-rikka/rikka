use std::collections::BTreeMap;

use glam::{Affine3A, Vec3};
use rikka_model_core::HumanBone;
use rikka_rk3d::{Bone, Document, ElementRef, Key, Owner, PartRef, Scope};

const PAIRED: f32 = 0.01;

/// Where a bone rests in the space of the model.
#[derive(Clone, Debug)]
pub struct BoneSpot {
    pub parent: Option<ElementRef>,
    pub human: Option<HumanBone>,
    pub local: Affine3A,
    pub world: Affine3A,
    /// The end of the bone, where one is known.
    pub tail: Option<Vec3>,
}

impl BoneSpot {
    #[must_use]
    pub fn head(&self) -> Vec3 {
        self.world.translation.into()
    }
}

/// Every bone of a document, of the skeleton and of parts, by its full reference.
#[derive(Clone, Debug, Default)]
pub struct Bones {
    spots: BTreeMap<ElementRef, BoneSpot>,
    order: Vec<ElementRef>,
}

fn local(bone: &Bone) -> Affine3A {
    Affine3A::from_rotation_translation(bone.rotation, bone.translation)
}

impl Bones {
    #[must_use]
    pub fn of(document: &Document) -> Bones {
        let body = Scope::Owner(Owner::Body);
        let mut waiting: Vec<(ElementRef, Scope, &Bone)> = document
            .body
            .skeleton
            .bones
            .iter()
            .map(|bone| (ElementRef::body(bone.key.clone()), body.clone(), bone))
            .collect();
        for (place, part) in document.parts() {
            let home = Scope::Part(place.clone());
            waiting.extend(
                part.definition
                    .bones
                    .iter()
                    .map(|bone| (place.element(bone.key.clone()), home.clone(), bone)),
            );
        }
        let mut bones = Bones::default();
        while !waiting.is_empty() {
            let before = waiting.len();
            waiting.retain(|(name, home, bone)| {
                let parent = bone.parent.as_ref().map(|parent| parent.resolved(home));
                let above = match &parent {
                    None => Affine3A::IDENTITY,
                    Some(parent) => match bones.spots.get(parent) {
                        Some(spot) => spot.world,
                        None => return true,
                    },
                };
                let local = local(bone);
                let world = above * local;
                bones.order.push(name.clone());
                bones.spots.insert(
                    name.clone(),
                    BoneSpot {
                        parent,
                        human: bone.human,
                        local,
                        world,
                        tail: bone.tail.map(|tail| world.transform_point3(tail)),
                    },
                );
                false
            });
            if waiting.len() == before {
                break;
            }
        }
        bones
    }

    #[must_use]
    pub fn get(&self, bone: &ElementRef) -> Option<&BoneSpot> {
        self.spots.get(bone)
    }

    /// Every bone, each after its parent.
    pub fn iter(&self) -> impl Iterator<Item = (&ElementRef, &BoneSpot)> {
        self.order
            .iter()
            .filter_map(|name| Some((name, self.spots.get(name)?)))
    }

    #[must_use]
    pub fn human(&self, bone: HumanBone) -> Option<&ElementRef> {
        self.iter()
            .find(|(_, spot)| spot.human == Some(bone))
            .map(|(name, _)| name)
    }

    /// Finds a bone by a full reference, by the name VRM gives it, such as `leftUpperArm`, or by
    /// its key alone, looked up in `part` first.
    #[must_use]
    pub fn named(&self, name: &str, part: Option<&PartRef>) -> Option<ElementRef> {
        if let Some(human) = HumanBone::from_name(name).and_then(|bone| self.human(bone)) {
            return Some(human.clone());
        }
        if name.contains('#') {
            let reference: ElementRef = name.parse().ok()?;
            let full = match part {
                Some(part) => reference.resolved(&Scope::Part(part.clone())),
                None => reference,
            };
            return self.spots.contains_key(&full).then_some(full);
        }
        let key = Key::new(name).ok()?;
        part.map(|part| part.element(key.clone()))
            .into_iter()
            .chain([ElementRef::body(key.clone())])
            .find(|bone| self.spots.contains_key(bone))
            .or_else(|| self.order.iter().find(|bone| bone.key == key).cloned())
    }

    #[must_use]
    pub fn children(&self, bone: &ElementRef) -> Vec<&ElementRef> {
        self.iter()
            .filter(|(_, spot)| spot.parent.as_ref() == Some(bone))
            .map(|(name, _)| name)
            .collect()
    }

    /// From where to where a bone reaches. Without a tail it reaches to its first child.
    #[must_use]
    pub fn reach(&self, bone: &ElementRef) -> Option<[Vec3; 2]> {
        let spot = self.get(bone)?;
        let end = spot
            .tail
            .or_else(|| Some(self.get(self.children(bone).first()?)?.head()))
            .unwrap_or_else(|| spot.head());
        Some([spot.head(), end])
    }

    /// The bone on the other side of the figure, for bones off the middle.
    #[must_use]
    pub fn partner(&self, bone: &ElementRef) -> Option<&ElementRef> {
        let head = self.get(bone)?.head();
        if head.x.abs() < PAIRED * 0.5 {
            return None;
        }
        let across = Vec3::new(-head.x, head.y, head.z);
        self.iter()
            .map(|(name, spot)| (name, spot.head().distance(across)))
            .filter(|(name, distance)| *distance < PAIRED && *name != bone)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(name, _)| name)
    }
}
