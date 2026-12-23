use std::collections::{BTreeMap, BTreeSet};

use rikka_mmd::Pmx;
use rikka_model_core::{MaterialId, NodeId, PartSlot};
use rikka_rk3d::{
    Bone, ElementRef, Key, KeyMaker, Lineage, ModelKind, Owner, Part, PartDefinition, PartMaterial,
    PartRef, Scope, Weights,
};
use rustc_hash::FxHashMap;

use super::geometry::{MorphPlace, Placing, Whole};
use super::{Reading, first_outfit};

fn layer(slot: PartSlot) -> i32 {
    match slot {
        PartSlot::Body | PartSlot::Face => 0,
        PartSlot::InnerTop | PartSlot::InnerBottom | PartSlot::Legwear => 10,
        PartSlot::Top | PartSlot::Bottom | PartSlot::Gloves | PartSlot::Other => 20,
        PartSlot::Shoes => 30,
        PartSlot::Hair | PartSlot::Accessories => 40,
    }
}

impl Reading<'_> {
    pub(super) fn read_parts(&mut self) {
        let world = self.model.world_transforms();
        let mut keys: BTreeMap<Owner, KeyMaker> = BTreeMap::new();
        for index in 0..self.model.nodes.len() {
            let node = NodeId(index as u32);
            let Some(mesh) = self.model.node(node).mesh else {
                continue;
            };
            let lineage = Lineage::derived(self.seed.clone().field(&(index as u32).to_le_bytes()));
            let placing = Placing {
                model: self.model,
                bones: &self.bones,
                world: &world,
            };
            let Some(whole) = placing.read(node, lineage) else {
                continue;
            };
            let materials: Vec<Option<MaterialId>> = self
                .model
                .mesh(mesh)
                .submeshes
                .iter()
                .map(|submesh| submesh.material)
                .collect();
            for (slot, submeshes) in self.groups(node, &materials) {
                self.read_part(node, &whole, slot, &submeshes, &materials, &mut keys);
            }
        }
        self.hand_out_bones();
    }

    fn groups(
        &self,
        node: NodeId,
        materials: &[Option<MaterialId>],
    ) -> Vec<(PartSlot, Vec<usize>)> {
        let name = &self.model.node(node).name;
        if self.kind == ModelKind::Prop {
            return vec![(PartSlot::Other, (0..materials.len().max(1)).collect())];
        }
        let aliases = self.model.material_aliases();
        let slots: Vec<PartSlot> = materials
            .iter()
            .map(|material| {
                let Some(material) = *material else {
                    return PartSlot::Other;
                };
                let alias = aliases
                    .iter()
                    .filter(|alias| alias.material == material)
                    .map(|alias| alias.name.as_str());
                let own = self.model.material(material).name.as_str();
                PartSlot::guess(std::iter::once(own).chain(alias))
            })
            .collect();
        let of_node = PartSlot::guess([name.as_str()]);
        let filled: Vec<PartSlot> = slots
            .iter()
            .map(|slot| match slot {
                PartSlot::Other => of_node,
                slot => *slot,
            })
            .collect();
        if !self.splits || filled.is_empty() {
            let known = filled.iter().copied().find(|slot| *slot != PartSlot::Other);
            let slot = match of_node {
                PartSlot::Other => known.unwrap_or(PartSlot::Other),
                slot => slot,
            };
            return vec![(slot, (0..materials.len().max(1)).collect())];
        }
        let mut groups: BTreeMap<PartSlot, Vec<usize>> = BTreeMap::new();
        for (submesh, slot) in filled.into_iter().enumerate() {
            groups.entry(slot).or_default().push(submesh);
        }
        groups.into_iter().collect()
    }

    fn read_part(
        &mut self,
        node: NodeId,
        whole: &Whole,
        slot: PartSlot,
        submeshes: &[usize],
        materials: &[Option<MaterialId>],
        keys: &mut BTreeMap<Owner, KeyMaker>,
    ) {
        let submesh_of = |face: usize| -> usize {
            whole
                .mesh
                .face_materials
                .get(face)
                .copied()
                .unwrap_or(0)
                .into()
        };
        let mut mesh = whole.mesh.with_faces(|id| {
            whole
                .mesh
                .face_index(id)
                .is_some_and(|face| submeshes.contains(&submesh_of(face)))
        });
        if mesh.face_count() == 0 {
            return;
        }
        let is_split = submeshes.len() < materials.len();
        if is_split {
            mesh.lineage = Lineage::derived(
                self.seed
                    .clone()
                    .field(&node.0.to_le_bytes())
                    .field(slot.id().as_bytes()),
            );
        }
        let held: Vec<Option<MaterialId>> = {
            let mut held: Vec<Option<MaterialId>> = Vec::new();
            for &submesh in submeshes {
                let material = materials.get(submesh).copied().flatten();
                if !held.contains(&material) {
                    held.push(material);
                }
            }
            held
        };
        let slots: Vec<u16> = mesh
            .faces
            .iter()
            .map(|&id| {
                let face = whole.mesh.face_index(id).unwrap_or(0);
                let material = materials.get(submesh_of(face)).copied().flatten();
                held.iter().position(|held| *held == material).unwrap_or(0) as u16
            })
            .collect();
        mesh.face_materials = match slots.iter().any(|&slot| slot != 0) {
            true => slots.into(),
            false => Vec::new().into(),
        };
        let mesh = mesh.without_unused();

        let owner = match self.kind == ModelKind::Character && slot.is_garment() {
            true => Owner::Outfit(first_outfit()),
            false => Owner::Body,
        };
        let own_name = self.model.node(node).name.clone();
        let name = match (is_split, &held[..]) {
            (false, _) => own_name,
            (true, [Some(only)]) => self.model.material(*only).name.clone(),
            (true, _) => slot.id().to_owned(),
        };
        let keys = keys.entry(owner.clone()).or_default();
        let key = keys.make(if is_split { slot.id() } else { &name }, slot.id());
        let place = PartRef::new(owner, key);
        let mut definition = PartDefinition::new(name, slot);
        definition.layer = layer(slot);
        definition.materials = self.part_materials(&held);
        if mesh.weights.is_none() {
            definition.attach = self
                .bones
                .holder(self.model, node)
                .map(|at| self.bones.place(at));
        }
        let mut part = Part {
            definition,
            mesh,
            levels: BTreeMap::new(),
        };
        let weights = &self.model.node(node).morph_weights;
        for (index, key) in whole.morphs.iter().enumerate() {
            let Some(morph) = part.mesh.morphs.iter_mut().find(|morph| morph.key == *key) else {
                continue;
            };
            let value = weights.get(index).copied().unwrap_or(0.0);
            if value.is_finite() {
                morph.default = value;
                morph.min = value.min(0.0);
                morph.max = value.max(1.0);
            }
            self.morphs
                .entry((node, index as u32))
                .or_default()
                .push(MorphPlace {
                    part: place.clone(),
                    morph: key.clone(),
                });
        }
        self.nodes.entry(node).or_default().push(place.clone());
        self.parts.insert(place, part);
    }

    fn part_materials(&self, held: &[Option<MaterialId>]) -> Vec<PartMaterial> {
        let mut keys = KeyMaker::new();
        held.iter()
            .enumerate()
            .map(|(index, material)| {
                let name = material
                    .map(|material| self.model.material(material).name.clone())
                    .unwrap_or_default();
                PartMaterial {
                    key: keys.make(&name, &format!("slot-{}", index + 1)),
                    material: pending(*material),
                }
            })
            .collect()
    }

    fn hand_out_bones(&mut self) {
        let mut users: Vec<BTreeSet<PartRef>> = vec![BTreeSet::new(); self.bones.len()];
        let known: FxHashMap<&Key, usize> = (0..self.bones.len())
            .map(|at| (self.bones.key(at), at))
            .collect();
        let mut pulls = BTreeMap::new();
        for (place, part) in &self.parts {
            if let Some(weights) = &part.mesh.weights {
                let joints: Vec<Option<usize>> = weights
                    .joints
                    .iter()
                    .map(|joint| known.get(&joint.key).copied())
                    .collect();
                for &at in joints.iter().flatten() {
                    users[at].insert(place.clone());
                }
                pulls.insert(place.clone(), self.pull(weights, &joints));
            }
            if let Some(attach) = &part.definition.attach
                && let Some(&at) = known.get(&attach.key)
            {
                users[at].insert(place.clone());
            }
        }
        self.pulls = pulls;
        let mut together: Vec<Vec<usize>> = Vec::new();
        if let Some(vrm) = self.model.extensions.get::<rikka_vrm::Vrm>() {
            together.extend(vrm.spring_bone.springs.iter().map(|spring| {
                spring
                    .joints
                    .iter()
                    .filter_map(|joint| self.bones.index(joint.node))
                    .collect()
            }));
            together.extend(vrm.constraints.iter().map(|constraint| {
                [constraint.node, constraint.constraint.source()]
                    .into_iter()
                    .filter_map(|node| self.bones.index(node))
                    .collect::<Vec<_>>()
            }));
        }
        if let Some(pmx) = self.model.extensions.get::<Pmx>() {
            let node = |bone: usize| {
                pmx.bones
                    .get(bone)
                    .and_then(|bone| self.bones.index(bone.node))
            };
            for (at, bone) in pmx.bones.iter().enumerate() {
                if let Some(ik) = &bone.ik {
                    let links = ik.links.iter().map(|link| link.bone);
                    let group = links.chain([at, ik.target]).filter_map(node).collect();
                    together.push(group);
                }
                if let Some(append) = &bone.append {
                    together.push([at, append.parent].into_iter().filter_map(node).collect());
                }
            }
        }
        if let Some(unity) = self.model.extensions.get::<rikka_unity::UnityAvatar>() {
            together.extend(unity.groups().map(|group| {
                group
                    .into_iter()
                    .filter_map(|node| self.bones.index(node))
                    .collect()
            }));
        }
        let owners: BTreeMap<PartRef, PartSlot> = self
            .parts
            .iter()
            .map(|(place, part)| (place.clone(), part.definition.slot))
            .collect();
        let is_character = self.kind == ModelKind::Character;
        self.bones.hand_out(
            &users,
            |place| {
                is_character
                    && owners
                        .get(place)
                        .is_some_and(|slot| slot.is_garment() || *slot == PartSlot::Hair)
            },
            &together,
        );
    }

    pub(super) fn read_skeleton(&mut self) {
        let mut held: BTreeMap<Option<PartRef>, Vec<Bone>> = BTreeMap::new();
        for at in 0..self.bones.len() {
            let bone = self.bones.bone(self.model, at);
            held.entry(self.bones.owners[at].clone())
                .or_default()
                .push(bone);
        }
        let places: FxHashMap<Key, ElementRef> = (0..self.bones.len())
            .map(|at| (self.bones.key(at).clone(), self.bones.place(at)))
            .collect();
        for (place, part) in &mut self.parts {
            let home = Scope::Part(place.clone());
            let seen = |bone: &ElementRef| match places.get(&bone.key) {
                Some(held) if held.scope == home => ElementRef::local(bone.key.clone()),
                Some(held) => held.clone(),
                None => bone.clone(),
            };
            if let Some(weights) = &mut part.mesh.weights {
                for joint in &mut weights.joints {
                    *joint = seen(joint);
                }
            }
            if let Some(attach) = &mut part.definition.attach {
                *attach = seen(attach);
            }
            if let Some(bones) = held.remove(&Some(place.clone())) {
                part.definition.bones = bones;
            }
        }
        self.document.body.skeleton.bones = held.remove(&None).unwrap_or_default();
    }

    pub(super) fn seen(&self, at: usize, home: &Scope) -> ElementRef {
        let place = self.bones.place(at);
        match place.scope == *home {
            true => ElementRef::local(place.key),
            false => place,
        }
    }

    pub(super) fn part_for(&self, at: usize) -> Option<PartRef> {
        if let Some(owner) = &self.bones.owners[at] {
            return Some(owner.clone());
        }
        self.pulls
            .iter()
            .map(|(place, pull)| (place, pull[at]))
            .filter(|(_, pull)| *pull > 0.0)
            .max_by(|(_, one), (_, other)| one.total_cmp(other))
            .map(|(place, _)| place.clone())
            .or_else(|| self.main_part())
    }

    fn pull(&self, weights: &Weights, joints: &[Option<usize>]) -> Vec<f32> {
        let mut pull = vec![0.0; self.bones.len()];
        for (&joint, weight) in weights.bones.iter().zip(weights.values.iter()) {
            if let Some(at) = joints[joint as usize] {
                pull[at] += weight;
            }
        }
        for at in (0..pull.len()).rev() {
            if let Some(parent) = self.bones.parent(at) {
                pull[parent] += pull[at];
            }
        }
        pull
    }
}

const PENDING: &str = "pending";

pub(super) fn pending(material: Option<MaterialId>) -> ElementRef {
    let number = material.map_or(0, |material| material.0 + 1);
    let key = Key::new(format!("{PENDING}-{number}")).expect("the name is a key");
    ElementRef::local(key)
}

pub(super) fn pending_material(place: &ElementRef) -> Option<MaterialId> {
    let number: u32 = place
        .key
        .as_str()
        .strip_prefix(PENDING)?
        .strip_prefix('-')?
        .parse()
        .ok()?;
    number.checked_sub(1).map(MaterialId)
}
