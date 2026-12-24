mod attribute;
mod check;
mod header;
mod identity;
mod morph;
mod polymesh;
mod topology;
mod weights;

use std::collections::BTreeMap;

use glam::Vec3;

pub use attribute::{Attribute, AttributeValues, ColorLayer, ElementKind, UvMap};
pub(crate) use identity::IdShift;
pub use identity::Origin;
pub use morph::{ColorDeltas, CornerDeltas, InBetween, Morph, MorphCategory, MorphShape};
pub use polymesh::{IdLost, REGION_PREFIX};
pub use topology::{EdgeFlags, Topology, Triangles};
pub use weights::{Skinning, Spherical, Weights};

pub(crate) use check::check;
pub(crate) use header::{ArrayReader, MeshHeader, StoredArray};

use crate::array::Array;
use crate::digest::Lineage;
use crate::key::Key;

/// The place of a corner that survives edits elsewhere: the id of its face, the id of its
/// point, and how many corners of that face name the point before it.
pub type CornerId = [u32; 3];

/// A polygon mesh at rest. Points and faces are sorted by ids that are never used again.
#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub lineage: Lineage,
    pub derived_from: Option<Origin>,
    pub next_point_id: u32,
    pub next_face_id: u32,
    pub points: Array<u32>,
    pub positions: Array<Vec3>,
    pub faces: Array<u32>,
    /// The first corner of every face, and the number of corners.
    pub face_offsets: Array<u32>,
    /// The index, not the id, of the point at every corner.
    pub corners: Array<u32>,
    /// The ids of all faces in the order they are drawn, when that is not the order of ids.
    pub draw_order: Array<u32>,
    /// The material slot of every face, when the part has several.
    pub face_materials: Array<u16>,
    /// The ids of faces that are not shaded smoothly.
    pub flat_faces: Array<u32>,
    /// Pairs of point ids, the smaller one first.
    pub edges: Array<[u32; 2]>,
    pub edge_flags: Array<u8>,
    /// Set normals of every corner. Without them normals follow from the shape.
    pub normals: Array<Vec3>,
    pub uv_maps: Vec<UvMap>,
    pub colors: Vec<ColorLayer>,
    pub weights: Option<Weights>,
    /// How every point follows its bones; see [`Skinning`]. All linear when empty.
    pub skinning: Array<u8>,
    pub spherical: Spherical,
    pub outline_scale: Array<f32>,
    pub attributes: BTreeMap<Key, Attribute>,
    pub regions: BTreeMap<Key, Region>,
    pub morphs: Vec<Morph>,
}

/// A named set of faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub name: String,
    pub faces: Array<u32>,
}

impl Mesh {
    /// A mesh without points.
    #[must_use]
    pub fn new(lineage: Lineage) -> Mesh {
        Mesh {
            lineage,
            derived_from: None,
            next_point_id: 1,
            next_face_id: 1,
            points: Array::new(),
            positions: Array::new(),
            faces: Array::new(),
            face_offsets: Array::from(vec![0]),
            corners: Array::new(),
            draw_order: Array::new(),
            face_materials: Array::new(),
            flat_faces: Array::new(),
            edges: Array::new(),
            edge_flags: Array::new(),
            normals: Array::new(),
            uv_maps: Vec::new(),
            colors: Vec::new(),
            weights: None,
            skinning: Array::new(),
            spherical: Spherical::default(),
            outline_scale: Array::new(),
            attributes: BTreeMap::new(),
            regions: BTreeMap::new(),
            morphs: Vec::new(),
        }
    }

    #[must_use]
    pub fn point_count(&self) -> usize {
        self.points.len()
    }

    #[must_use]
    pub fn face_count(&self) -> usize {
        self.faces.len()
    }

    #[must_use]
    pub fn corner_count(&self) -> usize {
        self.corners.len()
    }

    /// The number of triangles every face splits into together.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.corner_count().saturating_sub(2 * self.face_count())
    }

    #[must_use]
    pub fn face_corners(&self, face: usize) -> std::ops::Range<usize> {
        self.face_offsets[face] as usize..self.face_offsets[face + 1] as usize
    }

    /// How many elements of a kind the mesh lists.
    #[must_use]
    pub fn element_count(&self, kind: ElementKind) -> usize {
        match kind {
            ElementKind::Point => self.point_count(),
            ElementKind::Edge => self.edges.len(),
            ElementKind::Face => self.face_count(),
            ElementKind::Corner => self.corner_count(),
        }
    }

    #[must_use]
    pub fn point_index(&self, id: u32) -> Option<usize> {
        self.points.binary_search(&id).ok()
    }

    #[must_use]
    pub fn face_index(&self, id: u32) -> Option<usize> {
        self.faces.binary_search(&id).ok()
    }

    #[must_use]
    pub fn morph(&self, key: &str) -> Option<&Morph> {
        self.morphs.iter().find(|morph| morph.key.as_str() == key)
    }

    #[must_use]
    pub fn uv_map_or_first(&self, key: Option<&Key>) -> Option<&UvMap> {
        match key {
            Some(key) => self.uv_map(key.as_str()),
            None => self.uv_maps.first(),
        }
    }

    #[must_use]
    pub fn uv_map(&self, key: &str) -> Option<&UvMap> {
        self.uv_maps.iter().find(|map| map.key.as_str() == key)
    }

    /// The id of every corner.
    #[must_use]
    pub fn corner_ids(&self) -> Vec<CornerId> {
        let mut ids = Vec::with_capacity(self.corner_count());
        for face in 0..self.face_count() {
            let corners = &self.corners[self.face_corners(face)];
            for (at, &point) in corners.iter().enumerate() {
                let before = corners[..at]
                    .iter()
                    .filter(|&&other| other == point)
                    .count();
                ids.push([self.faces[face], self.points[point as usize], before as u32]);
            }
        }
        ids
    }

    /// The index of a corner.
    #[must_use]
    pub fn corner_index(&self, [face, point, occurrence]: CornerId) -> Option<usize> {
        let corners = self.face_corners(self.face_index(face)?);
        let point = self.point_index(point)? as u32;
        corners
            .filter(|&corner| self.corners[corner] == point)
            .nth(occurrence as usize)
    }

    /// The indices of the faces in the order they are drawn.
    #[must_use]
    pub fn drawn_faces(&self) -> Vec<u32> {
        match self.draw_order.is_empty() {
            true => (0..self.face_count() as u32).collect(),
            false => self
                .draw_order
                .iter()
                .filter_map(|&id| self.face_index(id))
                .map(|face| face as u32)
                .collect(),
        }
    }
}
