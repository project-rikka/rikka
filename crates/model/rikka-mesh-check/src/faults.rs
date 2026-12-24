use glam::Vec3;
use rikka_polymesh::{EdgeKind, Polymesh};
use rikka_spatial::{TriangleBvh, TriangleIntersection, intersect_triangles};
use rustc_hash::{FxHashMap, FxHashSet};

const FLAT: f32 = 1e-6;
const SHORT: f32 = 1e-6;

/// The broken spots of a mesh, by element index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    /// Edges more than two faces share.
    pub crowded_edges: Vec<u32>,
    /// Edges whose two faces look to opposite sides.
    pub twisted_edges: Vec<u32>,
    /// Faces of closed pieces that look inwards.
    pub inverted_faces: Vec<u32>,
    /// Faces without an area.
    pub flat_faces: Vec<u32>,
    /// Faces over the same points as another.
    pub doubled_faces: Vec<u32>,
    /// Points where separate fans of faces meet.
    pub pinched_points: Vec<u32>,
    /// Points neither a face nor an edge uses.
    pub loose_points: Vec<u32>,
    /// Edges no face uses.
    pub loose_edges: Vec<u32>,
    /// Pairs of faces that cut through each other.
    pub crossings: Vec<[u32; 2]>,
}

impl Faults {
    /// Looks at everything but crossings, which take longer.
    #[must_use]
    pub fn of(mesh: &Polymesh) -> Faults {
        let kinds = mesh.edge_kinds();
        let orientation = mesh.orientation();
        let mut seen = FxHashSet::default();
        Faults {
            crowded_edges: marked(kinds.iter().map(|kind| *kind == EdgeKind::NonManifold)),
            twisted_edges: marked(orientation.inconsistent_edges.iter().copied()),
            inverted_faces: marked((0..mesh.face_count()).map(|face| {
                orientation.flipped[face]
                    && orientation.closed[orientation.components.ids[face] as usize]
            })),
            flat_faces: marked((0..mesh.face_count()).map(|face| is_flat(mesh, face))),
            doubled_faces: marked((0..mesh.face_count()).map(|face| {
                let mut points = mesh.face_verts(face).to_vec();
                points.sort_unstable();
                !seen.insert(points)
            })),
            pinched_points: pinched(mesh),
            loose_points: marked(mesh.loose_points().into_iter()),
            loose_edges: marked(mesh.loose_edges().into_iter()),
            crossings: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_crossings(mut self, mesh: &Polymesh) -> Faults {
        self.crossings = crossings(mesh);
        self
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Faults::default()
    }
}

fn marked(flags: impl Iterator<Item = bool>) -> Vec<u32> {
    flags
        .enumerate()
        .filter(|(_, flag)| *flag)
        .map(|(index, _)| index as u32)
        .collect()
}

fn is_flat(mesh: &Polymesh, face: usize) -> bool {
    let verts = mesh.face_verts(face);
    let at = |index: usize| mesh.positions[verts[index % verts.len()] as usize];
    let longest = (0..verts.len())
        .map(|index| at(index).distance(at(index + 1)))
        .fold(0.0f32, f32::max);
    if longest <= SHORT {
        return true;
    }
    let area = (1..verts.len() - 1)
        .map(|index| (at(index) - at(0)).cross(at(index + 1) - at(0)))
        .sum::<Vec3>()
        .length()
        * 0.5;
    area <= longest * longest * FLAT.sqrt() * 0.1
}

fn pinched(mesh: &Polymesh) -> Vec<u32> {
    let owners = mesh.corner_faces();
    let point_corners = mesh.point_corners();
    marked((0..mesh.point_count()).map(|point| {
        let corners = point_corners.get(point);
        if corners.len() < 2 {
            return false;
        }
        let mut by_edge: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        for (index, &corner) in corners.iter().enumerate() {
            let face = owners[corner as usize] as usize;
            let before = mesh.previous_corner(face, corner as usize);
            for edge in [
                mesh.corner_edges[corner as usize],
                mesh.corner_edges[before],
            ] {
                by_edge.entry(edge).or_default().push(index);
            }
        }
        let mut reached = vec![false; corners.len()];
        let mut waiting = vec![0];
        reached[0] = true;
        while let Some(index) = waiting.pop() {
            for together in by_edge.values().filter(|list| list.contains(&index)) {
                for &other in together {
                    if !std::mem::replace(&mut reached[other], true) {
                        waiting.push(other);
                    }
                }
            }
        }
        reached.contains(&false)
    }))
}

fn crossings(mesh: &Polymesh) -> Vec<[u32; 2]> {
    let triangulation = mesh.triangulate();
    let Ok(tree) = TriangleBvh::new(mesh.positions.clone(), triangulation.points(mesh)) else {
        return Vec::new();
    };
    let mut pairs: Vec<[u32; 2]> = Vec::new();
    tree.bvh().for_each_self_overlap(|first, second| {
        let mut faces = [first, second].map(|triangle| triangulation.faces[triangle as usize]);
        faces.sort_unstable();
        let others = mesh.face_verts(faces[1] as usize);
        let touches = mesh.face_verts(faces[0] as usize).iter().any(|&point| {
            let place = mesh.positions[point as usize];
            others.iter().any(|&other| {
                other == point || mesh.positions[other as usize].distance(place) <= SHORT
            })
        });
        if touches {
            return;
        }
        if let Some(TriangleIntersection::Segment { start, end }) =
            intersect_triangles(tree.triangle(first), tree.triangle(second))
            && start.distance(end) > SHORT
        {
            pairs.push(faces);
        }
    });
    pairs.sort_unstable();
    pairs.dedup();
    pairs
}
