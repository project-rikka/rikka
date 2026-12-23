use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::{Expression, Materials, Part, Skeleton};
use crate::key::Key;
use crate::reference::{ElementRef, PartRef};

/// The body every outfit is worn on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Body {
    pub definition: BodyDefinition,
    pub skeleton: Skeleton,
    pub expressions: Vec<Expression>,
    pub materials: Materials,
    pub parts: BTreeMap<Key, Arc<Part>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyDefinition {
    /// The parts worn before any outfit changes them.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub wear: BTreeSet<PartRef>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub shapes: BTreeMap<Key, BodyShape>,
}

/// A named measure of the figure, such as height, that moves morphs and bones together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyShape {
    pub name: String,
    pub default: f32,
    pub min: f32,
    pub max: f32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub morphs: Vec<ShapeMorph>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<ShapeBone>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeMorph {
    pub morph: ElementRef,
    pub weight: f32,
}

/// How far a bone moves when the shape is at 1.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeBone {
    pub bone: ElementRef,
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}
