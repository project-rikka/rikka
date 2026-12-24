use std::collections::BTreeMap;

use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

use super::CornerId;
use crate::array::{Array, Element};
use crate::document::Names;
use crate::key::Key;

/// A deformation of one mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Morph {
    pub key: Key,
    pub name: String,
    pub names: Names,
    pub category: MorphCategory,
    pub default: f32,
    pub min: f32,
    pub max: f32,
    /// What is added at a weight of 1.
    pub shape: MorphShape,
    /// Shapes passed on the way there.
    pub between: BTreeMap<Key, InBetween>,
}

impl Morph {
    #[must_use]
    pub fn new(key: Key, name: impl Into<String>) -> Morph {
        Morph {
            key,
            name: name.into(),
            names: Names::new(),
            category: MorphCategory::Other,
            default: 0.0,
            min: 0.0,
            max: 1.0,
            shape: MorphShape::default(),
            between: BTreeMap::new(),
        }
    }

    /// The same names and limits, moving nothing.
    pub(crate) fn without_shapes(&self) -> Morph {
        let between = self.between.iter().map(|(key, between)| {
            let still = InBetween {
                weight: between.weight,
                shape: MorphShape::default(),
            };
            (key.clone(), still)
        });
        Morph {
            names: self.names.clone(),
            category: self.category,
            default: self.default,
            min: self.min,
            max: self.max,
            between: between.collect(),
            ..Morph::new(self.key.clone(), self.name.clone())
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MorphCategory {
    Eyebrow,
    Eye,
    Mouth,
    Face,
    Body,
    #[default]
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InBetween {
    pub weight: f32,
    pub shape: MorphShape,
}

/// What a morph adds to positions, normals, texture coordinates and colours.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MorphShape {
    /// The ids of the points that move.
    pub points: Array<u32>,
    pub positions: Array<Vec3>,
    pub normals: CornerDeltas<Vec3>,
    pub uvs: BTreeMap<Key, CornerDeltas<Vec2>>,
    pub colors: BTreeMap<Key, ColorDeltas>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CornerDeltas<T: Element> {
    pub corners: Array<CornerId>,
    pub values: Array<T>,
}

impl<T: Element> Default for CornerDeltas<T> {
    fn default() -> CornerDeltas<T> {
        CornerDeltas {
            corners: Array::new(),
            values: Array::new(),
        }
    }
}

/// Deltas of a colour layer, on whatever that layer is on.
#[derive(Clone, Debug, PartialEq)]
pub enum ColorDeltas {
    Points {
        points: Array<u32>,
        values: Array<Vec4>,
    },
    Corners(CornerDeltas<Vec4>),
}
