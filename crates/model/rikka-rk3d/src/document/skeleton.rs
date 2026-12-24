use glam::{Quat, Vec3};
use rikka_model_core::HumanBone;
use serde::{Deserialize, Serialize};

use super::{Constraint, Names};
use crate::key::Key;
use crate::reference::ElementRef;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum RestPose {
    T,
    A,
    #[default]
    Other,
}

/// The bones of the body, with the constraints and collision shapes that stay when every
/// outfit is taken off.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skeleton {
    pub rest_pose: RestPose,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bones: Vec<Bone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub colliders: Vec<Collider>,
}

/// A bone at rest, which is also how meshes are bound to it. It has no scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bone {
    pub key: Key,
    pub name: String,
    #[serde(default, skip_serializing_if = "Names::is_empty")]
    pub names: Names,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<ElementRef>,
    pub translation: Vec3,
    pub rotation: Quat,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tail: Option<Vec3>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human: Option<HumanBone>,
}

impl Bone {
    #[must_use]
    pub fn new(key: Key, name: impl Into<String>, parent: Option<ElementRef>) -> Bone {
        Bone {
            key,
            name: name.into(),
            names: Names::new(),
            parent,
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            tail: None,
            human: None,
        }
    }
}

/// A shape swinging parts bounce off, in the space of its bone.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Collider {
    pub key: Key,
    pub name: String,
    pub bone: ElementRef,
    pub shape: ColliderShape,
    /// Pushes inwards, so that swinging parts stay inside the shape.
    pub inside: bool,
    /// Offered to the PhysBones of other people.
    pub global: bool,
    pub bones_as_spheres: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ColliderShape {
    Sphere { center: Vec3, radius: f32 },
    Capsule { start: Vec3, end: Vec3, radius: f32 },
    Plane { center: Vec3, normal: Vec3 },
}
