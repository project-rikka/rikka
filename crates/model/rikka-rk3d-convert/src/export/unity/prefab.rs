use std::borrow::Cow;
use std::collections::BTreeMap;

use glam::{Quat, Vec3};
use rikka_rk3d::Hasher;
use rikka_unity::{ModelObject, UnityGuid, UnityObject, UnityYaml, unity_yaml};
use rustc_hash::FxHashSet;

use super::script::Script;

const MODEL_ROOT: i64 = 100_100_000;
const GAME_OBJECT: u32 = 1;
const TRANSFORM: u32 = 4;
const BEHAVIOUR: u32 = 114;
const INSTANCE: u32 = 1001;

pub(super) type Fields = Vec<(Cow<'static, str>, UnityYaml)>;

#[derive(Default)]
pub(super) struct Record(pub(super) Fields);

impl Record {
    pub(super) fn set(
        &mut self,
        name: impl Into<Cow<'static, str>>,
        value: impl Into<UnityYaml>,
    ) -> &mut Record {
        self.0.push((name.into(), value.into()));
        self
    }

    pub(super) fn into_yaml(self) -> UnityYaml {
        UnityYaml::Fields(self.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Added(usize);

#[derive(Clone, Copy, Debug)]
pub(super) enum Holder<'a> {
    Model(&'a str),
    Added(Added),
}

struct Child {
    name: String,
    path: String,
    is_active: bool,
    object: i64,
    transform: i64,
    parent: Option<Added>,
    children: Vec<Added>,
    components: Vec<i64>,
}

pub(super) struct Prefab {
    seed: Hasher,
    model: UnityGuid,
    instance: i64,
    children: Vec<Child>,
    behaviours: Vec<UnityObject>,
    borrowed: BTreeMap<i64, UnityObject>,
    changes: Vec<UnityYaml>,
    added_components: Vec<UnityYaml>,
    taken: FxHashSet<i64>,
}

fn blank(object: UnityObject) -> UnityObject {
    object
        .field("m_ObjectHideFlags", 0)
        .field("m_CorrespondingSourceObject", UnityYaml::object(0))
        .field("m_PrefabInstance", UnityYaml::object(0))
        .field("m_PrefabAsset", UnityYaml::object(0))
}

impl Prefab {
    pub(super) fn new(seed: Hasher, model: UnityGuid) -> Prefab {
        let mut prefab = Prefab {
            seed,
            model,
            instance: 0,
            children: Vec::new(),
            behaviours: Vec::new(),
            borrowed: BTreeMap::new(),
            changes: Vec::new(),
            added_components: Vec::new(),
            taken: FxHashSet::default(),
        };
        prefab.instance = prefab.id("instance", "");
        prefab
    }

    fn id(&mut self, kind: &str, what: &str) -> i64 {
        let mut round = 0u32;
        loop {
            let digest = self
                .seed
                .clone()
                .field(kind.as_bytes())
                .field(what.as_bytes())
                .field(&round.to_le_bytes())
                .finish();
            let mut bytes = [0; 8];
            bytes.copy_from_slice(&digest.0[..8]);
            let id = i64::from_le_bytes(bytes) & i64::MAX;
            if id != 0 && self.taken.insert(id) {
                return id;
            }
            round += 1;
        }
    }

    fn source(&self, object: ModelObject, path: &str) -> UnityYaml {
        UnityYaml::imported(object.id(path), self.model)
    }

    pub(super) fn borrow(&mut self, object: ModelObject, path: &str) -> UnityYaml {
        let source = object.id(path);
        if let Some(known) = self.borrowed.get(&source) {
            return UnityYaml::object(known.id());
        }
        let id = self.id(object.name(), path);
        let borrowed = UnityObject::new(object.class(), object.name(), id)
            .stripped()
            .field("m_CorrespondingSourceObject", self.source(object, path))
            .field("m_PrefabInstance", UnityYaml::object(self.instance))
            .field("m_PrefabAsset", UnityYaml::object(0));
        self.borrowed.insert(source, borrowed);
        UnityYaml::object(id)
    }

    pub(super) fn change(
        &mut self,
        object: ModelObject,
        path: &str,
        property: impl Into<String>,
        value: impl Into<UnityYaml>,
    ) {
        let change = UnityYaml::fields([
            ("target", self.source(object, path)),
            ("propertyPath", property.into().into()),
            ("value", value.into()),
            ("objectReference", UnityYaml::object(0)),
        ]);
        self.changes.push(change);
    }

    pub(super) fn add_child(&mut self, parent: Option<Added>, name: &str) -> Added {
        let path = match parent {
            Some(Added(parent)) => format!("{}/{name}", self.children[parent].path),
            None => name.to_owned(),
        };
        let added = Added(self.children.len());
        let child = Child {
            object: self.id("object", &path),
            transform: self.id("transform", &path),
            name: name.to_owned(),
            path,
            is_active: true,
            parent,
            children: Vec::new(),
            components: Vec::new(),
        };
        self.children.push(child);
        if let Some(Added(parent)) = parent {
            self.children[parent].children.push(added);
        }
        added
    }

    pub(super) fn set_active(&mut self, Added(child): Added, is_active: bool) {
        self.children[child].is_active = is_active;
    }

    pub(super) fn object_of(&self, Added(child): Added) -> UnityYaml {
        UnityYaml::object(self.children[child].object)
    }

    pub(super) fn path_of(&self, Added(child): Added) -> &str {
        &self.children[child].path
    }

    pub(super) fn add_component(
        &mut self,
        holder: Holder<'_>,
        script: Script,
        fields: Record,
    ) -> i64 {
        let place = match holder {
            Holder::Model(path) => format!("model{path}"),
            Holder::Added(Added(child)) => self.children[child].path.clone(),
        };
        let id = self.id(script.name(), &place);
        let owner = match holder {
            Holder::Model(path) => {
                let added = UnityYaml::fields([
                    (
                        "targetCorrespondingSourceObject",
                        self.source(ModelObject::GameObject, path),
                    ),
                    ("insertIndex", (-1).into()),
                    ("addedObject", UnityYaml::object(id)),
                ]);
                self.added_components.push(added);
                self.borrow(ModelObject::GameObject, path)
            }
            Holder::Added(Added(child)) => {
                self.children[child].components.push(id);
                UnityYaml::object(self.children[child].object)
            }
        };
        let mut behaviour = blank(UnityObject::new(BEHAVIOUR, "MonoBehaviour", id))
            .field("m_GameObject", owner)
            .field("m_Enabled", 1)
            .field("m_EditorHideFlags", 0)
            .field("m_Script", script.reference())
            .field("m_Name", "")
            .field("m_EditorClassIdentifier", "");
        if let Some((name, value)) = script.preamble() {
            behaviour.set(name, value);
        }
        for (name, value) in fields.0 {
            behaviour.set(name, value);
        }
        self.behaviours.push(behaviour);
        id
    }

    pub(super) fn finish(mut self, name: &str) -> String {
        self.change(ModelObject::GameObject, "", "m_Name", name);
        let root = self.borrow(ModelObject::Transform, "");
        let mut objects = Vec::new();
        let mut added_objects = Vec::new();
        for child in &self.children {
            let components = std::iter::once(&child.transform)
                .chain(&child.components)
                .map(|id| UnityYaml::fields([("component", UnityYaml::object(*id))]));
            objects.push(
                blank(UnityObject::new(GAME_OBJECT, "GameObject", child.object))
                    .field("serializedVersion", 6)
                    .field("m_Component", UnityYaml::items(components))
                    .field("m_Layer", 0)
                    .field("m_Name", child.name.as_str())
                    .field("m_TagString", "Untagged")
                    .field("m_Icon", UnityYaml::object(0))
                    .field("m_NavMeshLayer", 0)
                    .field("m_StaticEditorFlags", 0)
                    .field("m_IsActive", child.is_active),
            );
            let transform_of =
                |Added(child): Added| UnityYaml::object(self.children[child].transform);
            let father = match child.parent {
                Some(parent) => transform_of(parent),
                None => root.clone(),
            };
            objects.push(
                blank(UnityObject::new(TRANSFORM, "Transform", child.transform))
                    .field("m_GameObject", UnityYaml::object(child.object))
                    .field("serializedVersion", 2)
                    .field("m_LocalRotation", Quat::IDENTITY)
                    .field("m_LocalPosition", Vec3::ZERO)
                    .field("m_LocalScale", Vec3::ONE)
                    .field("m_ConstrainProportionsScale", 0)
                    .field(
                        "m_Children",
                        UnityYaml::items(child.children.iter().copied().map(transform_of)),
                    )
                    .field("m_Father", father)
                    .field("m_LocalEulerAnglesHint", Vec3::ZERO),
            );
            if child.parent.is_none() {
                added_objects.push(UnityYaml::fields([
                    (
                        "targetCorrespondingSourceObject",
                        self.source(ModelObject::Transform, ""),
                    ),
                    ("insertIndex", (-1).into()),
                    ("addedObject", UnityYaml::object(child.transform)),
                ]));
            }
        }
        let modification = UnityYaml::fields([
            ("serializedVersion", 3.into()),
            ("m_TransformParent", UnityYaml::object(0)),
            ("m_Modifications", UnityYaml::Items(self.changes)),
            ("m_RemovedComponents", UnityYaml::Items(Vec::new())),
            ("m_RemovedGameObjects", UnityYaml::Items(Vec::new())),
            ("m_AddedGameObjects", UnityYaml::Items(added_objects)),
            ("m_AddedComponents", UnityYaml::Items(self.added_components)),
        ]);
        let instance = UnityObject::new(INSTANCE, "PrefabInstance", self.instance)
            .field("m_ObjectHideFlags", 0)
            .field("serializedVersion", 2)
            .field("m_Modification", modification)
            .field(
                "m_SourcePrefab",
                UnityYaml::imported(MODEL_ROOT, self.model),
            );
        unity_yaml(
            objects
                .iter()
                .chain(&self.behaviours)
                .chain([&instance])
                .chain(self.borrowed.values()),
        )
    }
}
