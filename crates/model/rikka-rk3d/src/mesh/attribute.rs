use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use crate::array::Array;
use crate::key::Key;

/// What a value belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ElementKind {
    Point,
    Edge,
    Face,
    Corner,
}

/// Texture coordinates of every corner, from the lower left of the image.
#[derive(Clone, Debug, PartialEq)]
pub struct UvMap {
    pub key: Key,
    pub name: String,
    pub values: Array<Vec2>,
    /// Which corners stay in place when the map is laid out again, zero or one for each. Empty
    /// when none does.
    pub pins: Array<u8>,
}

/// Colours of every point or every corner.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorLayer {
    pub key: Key,
    pub name: String,
    pub on: ElementKind,
    pub values: Array<Vec4>,
}

/// A free value on every element of one kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Attribute {
    pub name: String,
    pub on: ElementKind,
    pub values: AttributeValues,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AttributeValues {
    /// Zero or one.
    Bool(Array<u8>),
    Integer(Array<i32>),
    Float(Array<f32>),
    Float2(Array<Vec2>),
    Float3(Array<Vec3>),
    Color(Array<Vec4>),
}

impl AttributeValues {
    #[must_use]
    pub fn len(&self) -> usize {
        match self {
            Self::Bool(values) => values.len(),
            Self::Integer(values) => values.len(),
            Self::Float(values) => values.len(),
            Self::Float2(values) => values.len(),
            Self::Float3(values) => values.len(),
            Self::Color(values) => values.len(),
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
