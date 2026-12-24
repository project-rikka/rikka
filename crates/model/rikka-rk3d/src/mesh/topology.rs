use rikka_polymesh::Polymesh;
use rustc_hash::{FxHashMap, FxHashSet};

use super::Mesh;

/// What is marked on an edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct EdgeFlags(u8);

impl EdgeFlags {
    pub const SEAM: EdgeFlags = EdgeFlags(1);
    pub const SHARP: EdgeFlags = EdgeFlags(2);
    const KNOWN: u8 = 3;

    #[must_use]
    pub fn from_bits(bits: u8) -> Option<EdgeFlags> {
        (bits & !Self::KNOWN == 0).then_some(EdgeFlags(bits))
    }

    #[must_use]
    pub fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub fn contains(self, other: EdgeFlags) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub fn with(self, other: EdgeFlags, is_set: bool) -> EdgeFlags {
        match is_set {
            true => EdgeFlags(self.0 | other.0),
            false => EdgeFlags(self.0 & !other.0),
        }
    }
}

/// Which faces meet at every edge of a mesh.
#[derive(Clone, Debug, Default)]
pub struct Topology {
    edges: FxHashMap<[u32; 2], Vec<u32>>,
}

impl Topology {
    /// The ids of the faces on an edge, once for every side that runs along it.
    #[must_use]
    pub fn faces(&self, edge: [u32; 2]) -> &[u32] {
        self.edges.get(&edge).map_or(&[], Vec::as_slice)
    }

    /// Edges only one face touches.
    pub fn rims(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        self.edges
            .iter()
            .filter(|(_, faces)| faces.len() == 1)
            .map(|(&edge, _)| edge)
    }
}

fn pair(one: u32, other: u32) -> [u32; 2] {
    [one.min(other), one.max(other)]
}

impl Mesh {
    fn sides(&self) -> impl Iterator<Item = (u32, [u32; 2])> + '_ {
        (0..self.face_count()).flat_map(move |face| {
            let corners = self.face_corners(face);
            corners.clone().map(move |corner| {
                let next = match corner + 1 == corners.end {
                    true => corners.start,
                    false => corner + 1,
                };
                let id = |corner: usize| self.points[self.corners[corner] as usize];
                (self.faces[face], pair(id(corner), id(next)))
            })
        })
    }

    pub(crate) fn face_edges(&self) -> FxHashSet<[u32; 2]> {
        self.sides().map(|(_, edge)| edge).collect()
    }

    #[must_use]
    pub fn topology(&self) -> Topology {
        let mut topology = Topology::default();
        for (face, edge) in self.sides() {
            topology.edges.entry(edge).or_default().push(face);
        }
        topology
    }
}

/// The triangles a mesh is shown, checked and exported with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Triangles {
    /// The corners of every triangle.
    pub corners: Vec<[u32; 3]>,
    /// The index of the face every triangle belongs to.
    pub faces: Vec<u32>,
}

impl Triangles {
    /// The points of every triangle, by index.
    #[must_use]
    pub fn points(&self, mesh: &Mesh) -> Vec<[u32; 3]> {
        self.corners
            .iter()
            .map(|corners| corners.map(|corner| mesh.corners[corner as usize]))
            .collect()
    }
}

impl Mesh {
    /// Splits every face at rest, in the order the faces are drawn.
    #[must_use]
    pub fn triangles(&self) -> Triangles {
        let drawn = self.drawn_faces();
        let mut offsets = vec![0u32];
        let mut origins = Vec::with_capacity(self.corner_count());
        for &face in &drawn {
            origins.extend(self.face_corners(face as usize).map(|corner| corner as u32));
            offsets.push(origins.len() as u32);
        }
        let polymesh = Polymesh {
            positions: self.positions.to_vec(),
            face_offsets: offsets,
            corner_verts: origins
                .iter()
                .map(|&corner| self.corners[corner as usize])
                .collect(),
            corner_edges: vec![0; self.corner_count()],
            ..Polymesh::default()
        };
        let split = polymesh.triangulate();
        Triangles {
            corners: split
                .triangles
                .iter()
                .map(|corners| corners.map(|corner| origins[corner as usize]))
                .collect(),
            faces: split
                .faces
                .iter()
                .map(|&face| drawn[face as usize])
                .collect(),
        }
    }
}
