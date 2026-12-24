use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

use super::Axes;
use crate::digest::Digest;
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::PartRef;

/// What the mesh of a part is made from: a simpler mesh people edit and the modifiers that turn
/// it into the finished one. Whoever only shows the part never needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Construction {
    pub cage: Mesh,
    /// Applied from the first to the last.
    pub modifiers: Vec<Modifier>,
    /// What the finished mesh was built from. When it no longer fits, the mesh is out of date.
    pub built: Option<Digest>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    pub key: Key,
    pub name: String,
    pub enabled: bool,
    pub operation: ModifierOperation,
}

/// What a modifier does. Lengths are metres and angles degrees, in the space of the model.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum ModifierOperation {
    /// Adds the other side of every chosen axis.
    Mirror {
        axes: Axes,
        /// Cuts away what lies beyond the middle first.
        cut: Axes,
        /// Keeps the negative side of these axes when cutting.
        flipped: Axes,
        /// Joins points this close to the middle.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merge: Option<f32>,
    },
    Subdivide {
        levels: u8,
        /// Rounds the shape; otherwise it only splits faces.
        smooth: bool,
    },
    Thicken {
        thickness: f32,
        /// Where the given surface lies: -1 grows inwards, 1 outwards.
        offset: f32,
        /// Keeps the thickness at sharp corners.
        even: bool,
        /// Closes the open edges.
        rim: bool,
    },
    Bevel {
        width: f32,
        segments: u32,
        /// 0.5 is round, less is hollow, more is boxier.
        profile: f32,
        /// Bevels edges sharper than this; the ones with a bevel weight when absent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<f32>,
        /// Shades the flat faces beside it as flat.
        harden: bool,
    },
    Repeat {
        count: u32,
        offset: Vec3,
        /// The offset counts in sizes of the part instead of metres.
        relative: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merge: Option<f32>,
    },
    Combine {
        part: PartRef,
        how: Combination,
    },
    /// Joins points closer than this.
    Weld {
        distance: f32,
    },
    /// Lays the points onto another part.
    Wrap {
        part: PartRef,
        offset: f32,
        /// Only lifts points that lie inside the other part.
        outside_only: bool,
    },
    /// Bends the shape with a cage of points around it.
    Lattice {
        center: Vec3,
        turn: Quat,
        size: Vec3,
        resolution: [u32; 3],
        /// Where every point of the cage is, from -0.5 to 0.5 along each side at rest. The first
        /// side runs fastest.
        points: Vec<Vec3>,
    },
    Simplify {
        /// How many of the triangles stay, from 0 to 1.
        share: f32,
        symmetric: bool,
    },
    Triangulate,
    /// Shades edges sharper than this as sharp.
    SharpenEdges {
        angle: f32,
    },
    /// Lets large faces decide the shading of the points they share.
    WeightNormals {
        keep_sharp: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Combination {
    Union,
    Difference,
    Intersection,
}

impl ModifierOperation {
    /// The other part whose shape goes into the result.
    #[must_use]
    pub fn part(&self) -> Option<&PartRef> {
        match self {
            Self::Combine { part, .. } | Self::Wrap { part, .. } => Some(part),
            _ => None,
        }
    }

    pub(crate) fn part_mut(&mut self) -> Option<&mut PartRef> {
        match self {
            Self::Combine { part, .. } | Self::Wrap { part, .. } => Some(part),
            _ => None,
        }
    }
}
