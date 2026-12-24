use rikka_model_core::glam::{Quat, Vec2, Vec3, Vec4};
use rikka_model_core::{ImageId, NodeId, Sampler, Transform};
use rustc_hash::FxHashMap;

use crate::asset::{Reference, local_id};
use crate::prefab::Prefab;
use crate::yaml::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConstraintKind {
    Position,
    Rotation,
    Scale,
    Parent,
    Aim,
    LookAt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnityComponentKind {
    PhysBone,
    PhysBoneCollider,
    ContactSender,
    ContactReceiver,
    AvatarDescriptor,
    VrcConstraint(ConstraintKind),
    BuiltInConstraint(ConstraintKind),
}

const BUILT_IN: [(u32, ConstraintKind); 6] = [
    (1_818_360_609, ConstraintKind::Position),
    (1_818_360_610, ConstraintKind::Rotation),
    (1_818_360_608, ConstraintKind::Scale),
    (1_773_428_102, ConstraintKind::Parent),
    (895_512_359, ConstraintKind::Aim),
    (1_183_024_399, ConstraintKind::LookAt),
];

impl UnityComponentKind {
    pub(crate) fn of_class(class: u32) -> Option<Self> {
        BUILT_IN
            .iter()
            .find(|(known, _)| *known == class)
            .map(|(_, kind)| Self::BuiltInConstraint(*kind))
    }

    pub(crate) fn of_script(body: &Value) -> Option<Self> {
        let has = |name: &str| body.get(name).is_some();
        if has("pull") && has("ignoreTransforms") {
            return Some(Self::PhysBone);
        }
        if has("insideBounds") && has("bonesAsSpheres") {
            return Some(Self::PhysBoneCollider);
        }
        if has("collisionTags") {
            return Some(match has("receiverType") {
                true => Self::ContactReceiver,
                false => Self::ContactSender,
            });
        }
        if has("ViewPosition") && has("lipSync") {
            return Some(Self::AvatarDescriptor);
        }
        if !has("Sources") || !has("GlobalWeight") {
            return None;
        }
        let kind = match () {
            () if has("AimAxis") => ConstraintKind::Aim,
            () if has("Roll") => ConstraintKind::LookAt,
            () if has("AffectsPositionX") && has("AffectsRotationX") => ConstraintKind::Parent,
            () if has("AffectsPositionX") => ConstraintKind::Position,
            () if has("AffectsRotationX") => ConstraintKind::Rotation,
            () if has("AffectsScaleX") => ConstraintKind::Scale,
            () => return None,
        };
        Some(Self::VrcConstraint(kind))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum UnityValue {
    Text(String),
    /// A node and where the object that was meant lies below it.
    Node(NodeId, Transform),
    Component(usize),
    List(Vec<UnityValue>),
    Fields(UnityFields),
    Nothing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnityFields(Vec<(String, UnityValue)>);

impl UnityFields {
    #[must_use]
    pub fn get(&self, name: &str) -> Option<&UnityValue> {
        self.0
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value)
    }

    pub fn values(&self) -> impl Iterator<Item = &UnityValue> {
        self.0.iter().map(|(_, value)| value)
    }

    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name)? {
            UnityValue::Text(text) => Some(text),
            _ => None,
        }
    }

    #[must_use]
    pub fn number(&self, name: &str) -> Option<f32> {
        self.text(name)?.trim().parse().ok()
    }

    #[must_use]
    pub fn integer(&self, name: &str) -> Option<i64> {
        self.text(name)?.trim().parse().ok()
    }

    #[must_use]
    pub fn flag(&self, name: &str) -> Option<bool> {
        self.integer(name).map(|value| value != 0)
    }

    #[must_use]
    pub fn fields(&self, name: &str) -> Option<&UnityFields> {
        match self.get(name)? {
            UnityValue::Fields(fields) => Some(fields),
            _ => None,
        }
    }

    #[must_use]
    pub fn items(&self, name: &str) -> &[UnityValue] {
        match self.get(name) {
            Some(UnityValue::List(items)) => items,
            _ => &[],
        }
    }

    #[must_use]
    pub fn node(&self, name: &str) -> Option<NodeId> {
        self.placed(name).map(|(node, _)| node)
    }

    /// A node and where the object that was meant lies below it.
    #[must_use]
    pub fn placed(&self, name: &str) -> Option<(NodeId, Transform)> {
        match self.get(name)? {
            UnityValue::Node(node, offset) => Some((*node, *offset)),
            _ => None,
        }
    }

    pub fn nodes(&self, name: &str) -> impl Iterator<Item = NodeId> + '_ {
        self.items(name).iter().filter_map(|item| match item {
            UnityValue::Node(node, _) => Some(*node),
            _ => None,
        })
    }

    pub fn components(&self, name: &str) -> impl Iterator<Item = usize> + '_ {
        self.items(name).iter().filter_map(|item| match item {
            UnityValue::Component(index) => Some(*index),
            _ => None,
        })
    }

    #[must_use]
    pub fn vector(&self, name: &str) -> Option<Vec3> {
        let held = self.fields(name)?;
        Some(Vec3::new(
            held.number("x")?,
            held.number("y")?,
            held.number("z")?,
        ))
    }

    #[must_use]
    pub fn rotation(&self, name: &str) -> Option<Quat> {
        let held = self.fields(name)?;
        let vector = self.vector(name)?;
        Some(Quat::from_xyzw(
            vector.x,
            vector.y,
            vector.z,
            held.number("w")?,
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnityComponent {
    pub kind: UnityComponentKind,
    /// Absent when the component lies outside the model, below the root of the avatar.
    pub node: Option<NodeId>,
    pub offset: Transform,
    pub fields: UnityFields,
}

impl UnityComponent {
    pub(crate) fn nodes(&self) -> Vec<NodeId> {
        let mut found: Vec<NodeId> = self.node.into_iter().collect();
        let mut waiting: Vec<&UnityValue> = self.fields.values().collect();
        while let Some(value) = waiting.pop() {
            match value {
                UnityValue::Node(node, _) => found.push(*node),
                UnityValue::List(items) => waiting.extend(items),
                UnityValue::Fields(fields) => waiting.extend(fields.values()),
                UnityValue::Text(_) | UnityValue::Component(_) | UnityValue::Nothing => {}
            }
        }
        found
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnityMaterialValues {
    pub shader: String,
    pub queue: Option<i32>,
    pub keywords: Vec<String>,
    pub numbers: Vec<(String, f32)>,
    pub colors: Vec<(String, Vec4)>,
    pub textures: Vec<UnityTexture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UnityTexture {
    pub name: String,
    pub image: ImageId,
    pub offset: Vec2,
    pub scale: Vec2,
    pub sampler: Sampler,
}

pub(crate) struct RawComponent {
    pub(crate) id: i64,
    pub(crate) owner: i64,
    pub(crate) kind: UnityComponentKind,
    pub(crate) body: Value,
}

pub(crate) struct RawTransform {
    pub(crate) id: i64,
    pub(crate) object: i64,
    pub(crate) father: i64,
    pub(crate) local: Transform,
}

const HIDDEN: [&str; 9] = [
    "m_ObjectHideFlags",
    "m_CorrespondingSourceObject",
    "m_PrefabInstance",
    "m_PrefabAsset",
    "m_GameObject",
    "m_Enabled",
    "m_EditorHideFlags",
    "m_Script",
    "m_EditorClassIdentifier",
];

pub(crate) struct Resolving<'a> {
    pub(crate) prefab: &'a Prefab,
    pub(crate) place: &'a dyn Fn(i64) -> Option<Option<NodeId>>,
}

impl Resolving<'_> {
    fn place(&self, id: i64) -> Option<(Option<NodeId>, Transform)> {
        let mut offset = Transform::IDENTITY;
        let mut next = id;
        for _ in 0..=self.prefab.transforms.len() {
            if let Some(node) = (self.place)(next) {
                return Some((node, offset));
            }
            let held = self
                .prefab
                .transforms
                .iter()
                .find(|held| held.id == next || held.object == next)?;
            offset = Transform::from_matrix(held.local.to_matrix() * offset.to_matrix());
            next = held.father;
        }
        None
    }

    fn value(&self, value: &Value, components: &FxHashMap<i64, usize>) -> UnityValue {
        match value {
            Value::Scalar(text) => UnityValue::Text(text.clone()),
            Value::List(items) => UnityValue::List(
                items
                    .iter()
                    .map(|item| self.value(item, components))
                    .collect(),
            ),
            Value::Map(entries) => match value.get("fileID") {
                Some(_) if Reference::read(value).is_none() => {
                    let id = local_id(value).unwrap_or(0);
                    match (components.get(&id), self.place(id)) {
                        (Some(&index), _) => UnityValue::Component(index),
                        (None, Some((Some(node), offset))) => UnityValue::Node(node, offset),
                        (None, _) => UnityValue::Nothing,
                    }
                }
                Some(_) => UnityValue::Nothing,
                None => UnityValue::Fields(self.fields(entries, components)),
            },
        }
    }

    fn fields(
        &self,
        entries: &[(String, Value)],
        components: &FxHashMap<i64, usize>,
    ) -> UnityFields {
        UnityFields(
            entries
                .iter()
                .filter(|(name, _)| !HIDDEN.contains(&name.as_str()))
                .map(|(name, value)| (name.clone(), self.value(value, components)))
                .collect(),
        )
    }

    pub(crate) fn components(&self, first: usize) -> Vec<UnityComponent> {
        let placed: Vec<(&RawComponent, Option<NodeId>, Transform)> = self
            .prefab
            .components
            .iter()
            .filter_map(|raw| {
                let (node, offset) = self.place(raw.owner)?;
                Some((raw, node, offset))
            })
            .collect();
        let indices: FxHashMap<i64, usize> = placed
            .iter()
            .enumerate()
            .map(|(index, (raw, _, _))| (raw.id, first + index))
            .collect();
        placed
            .into_iter()
            .map(|(raw, node, offset)| UnityComponent {
                kind: raw.kind,
                node,
                offset,
                fields: self.fields(raw.body.entries(), &indices),
            })
            .collect()
    }
}
