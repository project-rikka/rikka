use rikka_model_core::glam::Vec3;
use rikka_model_core::path::{has_extension, stem};
use rikka_model_core::{
    Axis, Conversion, CoordinateSystem, Extension, Follow, Humanoid, MaterialId, MeshId, Model,
    NodeId, Rig, RigFacts,
};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::asset::{Guid, Meta, Reference};
use crate::component::{Resolving, UnityComponent, UnityMaterialValues};
use crate::model_object::ModelObject;
use crate::prefab::{self, Change, Prefab};
use crate::rig::Constrained;
use crate::source::Source;

pub(crate) const MODEL_EXTENSIONS: &[&str] = &["fbx", "obj", "dae", "blend"];
const ROOT_NAME: &str = "//RootNode";
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotationConstraint {
    pub node: NodeId,
    pub source: NodeId,
    pub weight: f32,
    pub axis: Option<Vec3>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnityAvatar {
    pub humanoid: Humanoid,
    pub swinging: Vec<NodeId>,
    pub constraints: Vec<RotationConstraint>,
    pub components: Vec<UnityComponent>,
    pub materials: Vec<(MaterialId, UnityMaterialValues)>,
}

impl UnityAvatar {
    #[must_use]
    pub fn bones(&self) -> Vec<NodeId> {
        self.components
            .iter()
            .flat_map(UnityComponent::nodes)
            .collect()
    }

    pub fn groups(&self) -> impl Iterator<Item = Vec<NodeId>> + '_ {
        self.components.iter().map(UnityComponent::nodes)
    }

    fn is_empty(&self) -> bool {
        self.humanoid.is_empty()
            && self.swinging.is_empty()
            && self.constraints.is_empty()
            && self.components.is_empty()
            && self.materials.is_empty()
    }
}

impl Extension for UnityAvatar {
    const NAME: &'static str = "UNITY_avatar";

    fn convert(&mut self, conversion: &Conversion) {
        for constraint in &mut self.constraints {
            constraint.axis = constraint
                .axis
                .map(|axis| conversion.vector(axis).normalize_or(axis));
        }
    }

    fn rig(&self, model: &Model) -> Option<Box<dyn Rig>> {
        (!self.constraints.is_empty())
            .then(|| Box::new(Constrained::new(model, self)) as Box<dyn Rig>)
    }

    fn describe_rig(&self, facts: &mut RigFacts) {
        if !self.humanoid.is_empty() && self.humanoid.missing().next().is_none() {
            facts.humanoid = Some(self.humanoid.clone());
        }
        facts.swinging.extend(&self.swinging);
        facts
            .follows
            .extend(self.constraints.iter().map(|constraint| Follow {
                node: constraint.node,
                source: constraint.source,
                ratio: constraint.weight,
            }));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    Root,
    Node(NodeId),
}

impl Place {
    fn node(self) -> Option<NodeId> {
        match self {
            Self::Node(node) => Some(node),
            Self::Root => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Object,
    Renderer,
}

struct Objects {
    places: FxHashMap<i64, (Place, Part)>,
}

impl Objects {
    fn of(model: &Model, meta: Option<&Meta>) -> Self {
        let mut places = FxHashMap::default();
        let mut name = |place: Place, path: &str| {
            for (object, part) in [
                (ModelObject::GameObject, Part::Object),
                (ModelObject::Transform, Part::Object),
                (ModelObject::SkinnedMeshRenderer, Part::Renderer),
                (ModelObject::MeshRenderer, Part::Renderer),
            ] {
                places.insert(object.id(path), (place, part));
            }
        };
        name(Place::Root, "");
        let mut paths = vec![String::new(); model.nodes.len()];
        for node in model.order() {
            let above = match model.node(node).parent {
                Some(parent) => paths[parent.index()].as_str(),
                None => "",
            };
            let path = format!("{above}/{}", model.node(node).name);
            name(Place::Node(node), &path);
            paths[node.index()] = path;
        }
        for (id, named) in meta.map(Meta::named_objects).unwrap_or_default() {
            let place = match named == ROOT_NAME {
                true => Some(Place::Root),
                false => model.find_node(named).map(Place::Node),
            };
            if let Some(place) = place {
                places.entry(id).or_insert((place, Part::Object));
            }
        }
        Self { places }
    }

    fn place(&self, id: i64) -> Option<Place> {
        self.places.get(&id).map(|(place, _)| *place)
    }

    fn node(&self, id: i64) -> Option<NodeId> {
        self.place(id)?.node()
    }

    fn renderer(&self, id: i64) -> Option<NodeId> {
        match self.places.get(&id)? {
            (Place::Node(node), Part::Renderer) => Some(*node),
            _ => None,
        }
    }
}

pub(crate) struct Family {
    prefabs: Vec<(Guid, String, String)>,
    uses: Vec<Vec<Guid>>,
}

impl Family {
    pub(crate) fn new(prefabs: Vec<(Guid, String, String)>) -> Self {
        let uses = prefabs
            .iter()
            .map(|(_, _, text)| prefab::sources(text))
            .collect();
        Self { prefabs, uses }
    }

    fn index(&self, guid: Guid) -> Option<usize> {
        self.prefabs.iter().position(|(known, _, _)| *known == guid)
    }

    pub(crate) fn guid(&self, prefab: usize) -> Guid {
        self.prefabs[prefab].0
    }

    pub(crate) fn path(&self, prefab: usize) -> &str {
        &self.prefabs[prefab].1
    }

    pub(crate) fn tops(&self) -> Vec<usize> {
        let used: FxHashSet<Guid> = self.uses.iter().flatten().copied().collect();
        (0..self.prefabs.len())
            .filter(|prefab| !used.contains(&self.guid(*prefab)))
            .collect()
    }

    fn closure(&self, top: usize) -> Vec<usize> {
        let mut reached = vec![top];
        let mut next = 0;
        while next < reached.len() {
            for used in &self.uses[reached[next]] {
                if let Some(prefab) = self.index(*used)
                    && !reached.contains(&prefab)
                {
                    reached.push(prefab);
                }
            }
            next += 1;
        }
        reached
    }

    pub(crate) fn sources(&self, top: usize) -> Vec<Guid> {
        let mut sources: Vec<Guid> = self
            .closure(top)
            .into_iter()
            .flat_map(|prefab| self.uses[prefab].iter().copied())
            .filter(|guid| self.index(*guid).is_none())
            .collect();
        sources.sort_unstable();
        sources.dedup();
        sources
    }

    fn top_wearing(&self, asset: Guid, model_stem: &str) -> Option<usize> {
        let affinity = |prefab: usize| {
            let name = stem(self.path(prefab)).to_lowercase();
            let model = model_stem.to_lowercase();
            match (
                name == model,
                name.starts_with(&model) || model.starts_with(&name),
            ) {
                (true, _) => 0,
                (false, true) => 1,
                (false, false) => 2,
            }
        };
        self.tops()
            .into_iter()
            .filter(|top| self.sources(*top).contains(&asset))
            .min_by_key(|top| (affinity(*top), self.path(*top).len(), *top))
    }
}

#[derive(Default)]
struct Wearing {
    changes: Vec<(i64, Change)>,
    removed: Vec<i64>,
}

#[derive(Default)]
struct Outfit {
    hidden: Vec<NodeId>,
    shapes: Vec<(NodeId, usize, f32)>,
    swinging: Vec<NodeId>,
    constraints: Vec<RotationConstraint>,
    components: Vec<UnityComponent>,
}

impl Outfit {
    fn of(
        family: &Family,
        top: usize,
        asset: Guid,
        objects: &Objects,
        model: &Model,
        humanoid: &Humanoid,
    ) -> Self {
        let parsed: Vec<(Guid, Prefab)> = family
            .closure(top)
            .into_iter()
            .map(|prefab| {
                (
                    family.guid(prefab),
                    Prefab::parse(&family.prefabs[prefab].2),
                )
            })
            .collect();
        let mut wearings: Vec<(Guid, Wearing)> = Vec::new();
        for (guid, prefab) in &parsed {
            for instance in prefab
                .instances
                .iter()
                .filter(|instance| instance.source == asset)
            {
                let of_asset = |reference: &Reference| reference.guid == asset;
                wearings.push((
                    *guid,
                    Wearing {
                        changes: instance
                            .changes
                            .iter()
                            .filter(|(target, _)| of_asset(target))
                            .map(|(target, change)| (target.file_id, change.clone()))
                            .collect(),
                        removed: instance
                            .removed
                            .iter()
                            .filter(|removed| of_asset(removed))
                            .map(|removed| removed.file_id)
                            .collect(),
                    },
                ));
            }
        }
        for (_, outer) in &parsed {
            for instance in &outer.instances {
                let Some((_, inner)) = parsed.iter().find(|(guid, _)| *guid == instance.source)
                else {
                    continue;
                };
                let through = |reference: &Reference| {
                    (reference.guid == instance.source)
                        .then(|| inner.origin(reference.file_id))
                        .flatten()
                        .filter(|origin| origin.guid == asset)
                        .map(|origin| origin.file_id)
                };
                for (_, wearing) in wearings
                    .iter_mut()
                    .filter(|(guid, _)| *guid == instance.source)
                {
                    wearing.changes.extend(
                        instance.changes.iter().filter_map(|(target, change)| {
                            Some((through(target)?, change.clone()))
                        }),
                    );
                    wearing
                        .removed
                        .extend(instance.removed.iter().filter_map(through));
                }
            }
        }

        let mut outfit = Self::default();
        outfit.wear(&wearings, objects, model);
        let worn: FxHashSet<Guid> = wearings.iter().map(|(guid, _)| *guid).collect();
        let node = |prefab: &Prefab, id: i64| {
            prefab
                .origin(id)
                .filter(|origin| origin.guid == asset)
                .and_then(|origin| objects.node(origin.file_id))
        };
        let human: FxHashSet<NodeId> = humanoid.bones().map(|(_, node)| node).collect();
        let mut swinging: FxHashSet<NodeId> = FxHashSet::default();
        for (_, prefab) in parsed.iter().filter(|(guid, _)| worn.contains(guid)) {
            for swing in &prefab.swings {
                let Some(root) = node(prefab, swing.root) else {
                    continue;
                };
                let ignored: Vec<NodeId> = swing
                    .ignored
                    .iter()
                    .filter_map(|ignored| node(prefab, *ignored))
                    .collect();
                let forked = swing.forks_stay && model.node(root).children.len() > 1;
                let mut pending: Vec<NodeId> = match forked {
                    true => model.node(root).children.clone(),
                    false => vec![root],
                };
                while let Some(next) = pending.pop() {
                    if ignored.contains(&next) {
                        continue;
                    }
                    if !human.contains(&next) {
                        swinging.insert(next);
                    }
                    pending.extend(&model.node(next).children);
                }
            }
            for turn in &prefab.turns {
                let (Some(owner), Some(source)) =
                    (node(prefab, turn.owner), node(prefab, turn.source))
                else {
                    continue;
                };
                if owner == source || outfit.constraints.iter().any(|known| known.node == owner) {
                    continue;
                }
                let chosen: Vec<Vec3> = AXES
                    .into_iter()
                    .zip(turn.axes)
                    .filter(|(_, affected)| *affected)
                    .map(|(axis, _)| axis)
                    .collect();
                outfit.constraints.push(RotationConstraint {
                    node: owner,
                    source,
                    weight: turn.weight,
                    axis: match chosen.as_slice() {
                        [axis] => Some(*axis),
                        _ => None,
                    },
                });
            }
        }
        for (_, prefab) in parsed.iter().filter(|(guid, _)| worn.contains(guid)) {
            let first = outfit.components.len();
            let found = Resolving {
                prefab,
                place: &|id| {
                    let origin = prefab.origin(id).filter(|origin| origin.guid == asset)?;
                    objects.place(origin.file_id).map(Place::node)
                },
            }
            .components(first);
            outfit.components.extend(found);
        }
        outfit.swinging = swinging.into_iter().collect();
        outfit.swinging.sort_unstable();
        outfit
    }

    fn wear(&mut self, wearings: &[(Guid, Wearing)], objects: &Objects, model: &Model) {
        if wearings.is_empty() {
            return;
        }
        let meshes: Vec<NodeId> = (0..model.nodes.len() as u32)
            .map(NodeId)
            .filter(|node| model.node(*node).mesh.is_some())
            .collect();
        let mut shown: FxHashSet<NodeId> = FxHashSet::default();
        for (_, wearing) in wearings {
            let mut inactive: FxHashMap<Place, bool> = FxHashMap::default();
            let mut disabled: FxHashMap<NodeId, bool> = FxHashMap::default();
            let mut shapes: FxHashMap<(NodeId, usize), f32> = FxHashMap::default();
            for (target, change) in &wearing.changes {
                match change {
                    Change::Active(active) => {
                        if let Some((place, Part::Object)) = objects.places.get(target) {
                            inactive.insert(*place, !*active);
                        }
                    }
                    Change::Enabled(enabled) => {
                        if let Some(node) = objects.renderer(*target) {
                            disabled.insert(node, !*enabled);
                        }
                    }
                    Change::BlendShape { index, weight } => {
                        if let Some(node) = objects.renderer(*target) {
                            shapes.insert((node, *index), *weight);
                        }
                    }
                }
            }
            for removed in &wearing.removed {
                if let Some(place) = objects.place(*removed) {
                    inactive.insert(place, true);
                }
            }
            let gone = |place: Place| inactive.get(&place).copied().unwrap_or(false);
            if gone(Place::Root) {
                continue;
            }
            for mesh in &meshes {
                let mut above = Some(*mesh);
                let mut cut = disabled.get(mesh).copied().unwrap_or(false);
                while let Some(node) = above.filter(|_| !cut) {
                    cut = gone(Place::Node(node));
                    above = model.node(node).parent;
                }
                if cut || !shown.insert(*mesh) {
                    continue;
                }
                self.shapes.extend(
                    shapes
                        .iter()
                        .filter(|((node, _), _)| node == mesh)
                        .map(|((node, index), weight)| (*node, *index, *weight)),
                );
            }
        }
        self.shapes
            .sort_unstable_by_key(|(node, index, _)| (*node, *index));
        self.hidden = meshes
            .into_iter()
            .filter(|mesh| !shown.contains(mesh))
            .collect();
    }
}

pub(crate) fn main_model(source: &Source, family: &Family, top: usize) -> Option<Guid> {
    let paths = source.paths();
    let mut models: Vec<(bool, &str, Guid)> = family
        .sources(top)
        .into_iter()
        .filter_map(|guid| {
            let (_, path) = paths.iter().find(|(known, _)| *known == guid)?;
            has_extension(path, MODEL_EXTENSIONS).then(|| {
                let human = source
                    .meta(guid)
                    .is_some_and(|meta| !meta.human_bones().is_empty());
                (!human, *path, guid)
            })
        })
        .collect();
    models.sort_unstable();
    models.first().map(|(_, _, guid)| *guid)
}

pub(crate) fn equip(
    source: &Source,
    model: &mut Model,
    asset: Guid,
    top: Option<Guid>,
    materials: Vec<(MaterialId, UnityMaterialValues)>,
) {
    model.metadata.coordinates = as_unity_reads(model.metadata.coordinates);
    let meta = source.meta(asset);
    let objects = Objects::of(model, meta.as_ref());
    let names = BoneNames::of(model);
    let mut humanoid = Humanoid::default();
    for (bone, name) in meta.as_ref().map(Meta::human_bones).unwrap_or_default() {
        if humanoid.bone(bone).is_none() {
            humanoid.set_bone(bone, names.find(name));
        }
    }

    let family = Family::new(source.prefabs(Some(asset)));
    let paths = source.paths();
    let asset_stem = paths
        .iter()
        .find(|(guid, _)| *guid == asset)
        .map_or("", |(_, path)| stem(path));
    let top = top
        .and_then(|top| family.index(top))
        .or_else(|| family.top_wearing(asset, asset_stem));
    let outfit = top.map_or_else(Outfit::default, |top| {
        Outfit::of(&family, top, asset, &objects, model, &humanoid)
    });

    for (node, index, weight) in &outfit.shapes {
        let shapes = model
            .node(*node)
            .mesh
            .map_or(0, |mesh| model.mesh(mesh).morph_targets.len());
        if *index < shapes {
            let weights = &mut model.nodes[node.index()].morph_weights;
            weights.resize(shapes, 0.0);
            weights[*index] = *weight;
        }
    }
    undress(model, &outfit.hidden);
    let avatar = UnityAvatar {
        humanoid,
        swinging: outfit.swinging,
        constraints: outfit.constraints,
        components: outfit.components,
        materials,
    };
    if !avatar.is_empty() {
        model.extensions.insert(avatar);
    }
    for companion in source.companions(&[]) {
        if !model.metadata.companions.contains(&companion) {
            model.metadata.companions.push(companion);
        }
    }
}

struct BoneNames<'a> {
    named: FxHashMap<&'a str, Vec<NodeId>>,
    joints: FxHashSet<NodeId>,
}

impl<'a> BoneNames<'a> {
    fn of(model: &'a Model) -> Self {
        let mut named: FxHashMap<&str, Vec<NodeId>> = FxHashMap::default();
        for index in 0..model.nodes.len() as u32 {
            let node = NodeId(index);
            named.entry(&model.node(node).name).or_default().push(node);
        }
        let joints = model
            .skins
            .iter()
            .flat_map(|skin| skin.joints.iter().copied())
            .collect();
        Self { named, joints }
    }

    fn find(&self, name: &str) -> Option<NodeId> {
        let nodes = self.named.get(name)?;
        nodes
            .iter()
            .copied()
            .find(|node| self.joints.contains(node))
            .or_else(|| nodes.first().copied())
    }
}

fn as_unity_reads(declared: CoordinateSystem) -> CoordinateSystem {
    match declared.up {
        Axis::Y => CoordinateSystem::CANONICAL,
        Axis::Z => CoordinateSystem::RIGHT_HANDED_Z_UP,
        _ => declared,
    }
}

fn undress(model: &mut Model, hidden: &[NodeId]) {
    if hidden.is_empty() {
        return;
    }
    for node in hidden {
        let node = &mut model.nodes[node.index()];
        node.mesh = None;
        node.skin = None;
        node.morph_weights.clear();
    }
    let worn: FxHashSet<MeshId> = model.nodes.iter().filter_map(|node| node.mesh).collect();
    let mut renumbered: Vec<Option<MeshId>> = Vec::with_capacity(model.meshes.len());
    let mut kept = 0;
    for index in 0..model.meshes.len() as u32 {
        renumbered.push(worn.contains(&MeshId(index)).then(|| {
            kept += 1;
            MeshId(kept - 1)
        }));
    }
    let mut index = 0;
    model.meshes.retain(|_| {
        index += 1;
        renumbered[index - 1].is_some()
    });
    for node in &mut model.nodes {
        node.mesh = node.mesh.and_then(|mesh| renumbered[mesh.index()]);
    }
}
