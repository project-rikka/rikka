use glam::Vec2;
use rikka_polymesh::Polymesh;
use rustc_hash::FxHashMap;

/// Faces that stay together, with the corners that share a place in the map.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chart {
    pub faces: Vec<u32>,
    /// The corners of the chart by the place they share.
    pub places: Vec<Vec<u32>>,
}

impl Chart {
    /// Where a map with one place per corner has the places of the chart.
    #[must_use]
    pub fn read(&self, uvs: &[Vec2]) -> Vec<Vec2> {
        let corners = self.places.iter();
        corners.map(|corners| uvs[corners[0] as usize]).collect()
    }

    /// Puts the places of the chart into a map with one place per corner.
    pub fn write(&self, places: &[Vec2], uvs: &mut [Vec2]) {
        for (corners, place) in self.places.iter().zip(places) {
            for &corner in corners {
                uvs[corner as usize] = *place;
            }
        }
    }

    /// The place of every corner.
    pub(crate) fn place_of(&self) -> FxHashMap<u32, usize> {
        let places = self.places.iter().enumerate();
        places
            .flat_map(|(place, corners)| corners.iter().map(move |&corner| (corner, place)))
            .collect()
    }
}

pub(crate) struct Unions(Vec<u32>);

impl Unions {
    pub(crate) fn new(count: usize) -> Unions {
        Unions((0..count as u32).collect())
    }

    pub(crate) fn root(&mut self, mut item: u32) -> u32 {
        while self.0[item as usize] != item {
            let parent = self.0[item as usize];
            self.0[item as usize] = self.0[parent as usize];
            item = self.0[item as usize];
        }
        item
    }

    pub(crate) fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        let (low, high) = (a.min(b), a.max(b));
        self.0[high as usize] = low;
    }
}

/// Parts the listed faces wherever `cuts` marks an edge.
#[must_use]
pub fn charts(mesh: &Polymesh, faces: &[u32], cuts: &[bool]) -> Vec<Chart> {
    let mut listed = vec![false; mesh.face_count()];
    for &face in faces {
        listed[face as usize] = true;
    }
    let owners = mesh.corner_faces();
    let mut face_sets = Unions::new(mesh.face_count());
    let mut corner_sets = Unions::new(mesh.corner_count());
    let edge_corners = mesh.edge_corners();
    for edge in (0..mesh.edge_count()).filter(|&edge| !cuts[edge]) {
        let &[first, second] = edge_corners.get(edge) else {
            continue;
        };
        let of = |corner: u32| owners[corner as usize] as usize;
        let (near, far) = (of(first), of(second));
        let points = [first, second].map(|corner| mesh.corner_verts[corner as usize]);
        if !listed[near] || !listed[far] || points[0] == points[1] {
            continue;
        }
        face_sets.join(near as u32, far as u32);
        corner_sets.join(first, mesh.next_corner(far, second as usize) as u32);
        corner_sets.join(second, mesh.next_corner(near, first as usize) as u32);
    }
    let mut order: Vec<u32> = Vec::new();
    let mut found: FxHashMap<u32, Chart> = FxHashMap::default();
    for face in (0..mesh.face_count()).filter(|&face| listed[face]) {
        let root = face_sets.root(face as u32);
        let chart = found.entry(root).or_insert_with(|| {
            order.push(root);
            Chart::default()
        });
        chart.faces.push(face as u32);
    }
    order
        .into_iter()
        .filter_map(|root| found.remove(&root))
        .map(|mut chart| {
            let mut places: FxHashMap<u32, usize> = FxHashMap::default();
            for &face in &chart.faces {
                for corner in mesh.face(face as usize) {
                    let root = corner_sets.root(corner as u32);
                    let place = *places.entry(root).or_insert_with(|| {
                        chart.places.push(Vec::new());
                        chart.places.len() - 1
                    });
                    chart.places[place].push(corner as u32);
                }
            }
            chart
        })
        .collect()
}
