use std::collections::BTreeSet;
use std::sync::Arc;

use glam::Vec2;
use rikka_mesh_edit::{EdgeId, EditMesh, FaceId, LoopId, SelectAction, SelectMode, VertId};
use rikka_polymesh::Polymesh;
use rikka_uv_unwrap::{Chart, charts};

/// Corners of one point closer than this share a place.
const TOGETHER: f32 = 1e-5;

/// One corner of the mesh and where the layout has it.
#[derive(Clone, Copy, Debug)]
struct Corner {
    corner: LoopId,
    edge: EdgeId,
    place: VertId,
    side: EdgeId,
}

/// A UV map as a flat mesh, which everything that works on meshes can pick from and move. Its
/// faces are those of the mesh, x is u, y is v, and seams part it.
#[derive(Clone, Debug)]
pub struct Layout {
    uv: String,
    flat: EditMesh,
    corners: Arc<[Corner]>,
    charts: Arc<[Chart]>,
    pinned: Vec<bool>,
}

/// The edges a map is parted along: seams, and edges whose sides lie apart.
fn cuts(whole: &Polymesh, uvs: &[Vec2]) -> Vec<bool> {
    let owners = whole.corner_faces();
    let around = whole.edge_corners();
    let seams = whole.uv_seams();
    let after = |corner: u32| whole.next_corner(owners[corner as usize] as usize, corner as usize);
    (0..whole.edge_count())
        .map(|edge| {
            let is_seam = seams.is_some_and(|seams| seams[edge]);
            let meets = |a: usize, b: usize| uvs[a].distance(uvs[b]) <= TOGETHER;
            is_seam
                || match around.get(edge) {
                    &[a, b] => !meets(a as usize, after(b)) || !meets(after(a), b as usize),
                    _ => false,
                }
        })
        .collect()
}

impl Layout {
    pub(crate) fn new(mesh: &EditMesh, uv: &str) -> Option<Layout> {
        let whole = mesh.to_polymesh();
        let uvs = whole.uv_map(uv)?;
        let faces: Vec<u32> = (0..whole.face_count() as u32).collect();
        let charts = charts(&whole, &faces, &cuts(&whole, uvs));
        let mut places = vec![0u32; whole.corner_count()];
        let mut positions = Vec::new();
        let held = whole.uv_pins(uv);
        let mut pinned = Vec::new();
        for corners in charts.iter().flat_map(|chart| &chart.places) {
            for &corner in corners {
                places[corner as usize] = positions.len() as u32;
            }
            positions.push(uvs[corners[0] as usize].extend(0.0));
            pinned.push(held.is_some_and(|held| {
                let mut corners = corners.iter();
                corners.any(|&corner| held[corner as usize])
            }));
        }
        let polygons = (0..whole.face_count()).map(|face| &places[whole.face(face)]);
        let sheet = Polymesh::from_polygons(positions, polygons);
        let mut flat = EditMesh::from_polymesh(&sheet).ok()?;
        let loops = mesh.faces().flat_map(|face| mesh.face_loops_vec(face));
        let corners: Arc<[Corner]> = loops
            .enumerate()
            .map(|(at, corner)| Corner {
                corner,
                edge: mesh.loop_edge(corner),
                place: VertId::new(places[at]),
                side: EdgeId::new(sheet.corner_edges[at]),
            })
            .collect();
        for corner in corners.iter() {
            if mesh.is_edge_seam(corner.edge) {
                flat.set_edge_seam(corner.side, true);
            }
        }
        for face in mesh.faces().filter(|&face| mesh.is_face_hidden(face)) {
            flat.hide_face(face, true);
        }
        let mut layout = Layout {
            uv: uv.to_owned(),
            flat,
            corners,
            charts: charts.into(),
            pinned,
        };
        layout.pick_like(mesh);
        Some(layout)
    }

    /// The name of the map.
    #[must_use]
    pub fn uv(&self) -> &str {
        &self.uv
    }

    #[must_use]
    pub fn mesh(&self) -> &EditMesh {
        &self.flat
    }

    /// Which points of the flat mesh are pinned.
    #[must_use]
    pub fn pinned(&self) -> &[bool] {
        &self.pinned
    }

    pub(crate) fn mesh_mut(&mut self) -> &mut EditMesh {
        &mut self.flat
    }

    pub(crate) fn charts(&self) -> &Arc<[Chart]> {
        &self.charts
    }

    /// Where every corner is.
    pub(crate) fn uvs(&self) -> Vec<Vec2> {
        let corners = self.corners.iter();
        corners
            .map(|corner| self.flat.position(corner.place).truncate())
            .collect()
    }

    pub(crate) fn place(&mut self, uvs: &[Vec2]) {
        for (corner, uv) in self.corners.iter().zip(uvs) {
            self.flat.set_position(corner.place, uv.extend(0.0));
        }
        self.flat.update_normals();
    }

    /// Whether the place of every corner is picked.
    pub(crate) fn picked(&self) -> Vec<bool> {
        let corners = self.corners.iter();
        corners
            .map(|corner| self.flat.is_vert_selected(corner.place))
            .collect()
    }

    /// Picks the places of the marked corners and no other.
    pub(crate) fn pick(&mut self, marked: &[bool]) {
        let mode = self.flat.select_mode();
        self.flat.set_select_mode(SelectMode::VERT);
        self.flat.select_all(SelectAction::Deselect);
        for (corner, _) in self
            .corners
            .iter()
            .zip(marked)
            .filter(|(_, marked)| **marked)
        {
            self.flat.select_vert(corner.place, true);
        }
        self.flat.select_flush_from_verts(true);
        self.flat.set_select_mode(mode);
    }

    pub(crate) fn pin(&mut self, mesh: &mut EditMesh, on: bool) {
        for (place, pinned) in self.pinned.iter_mut().enumerate() {
            if self.flat.is_vert_selected(VertId::new(place as u32)) {
                *pinned = on;
            }
        }
        if let Some(pins) = mesh.uv_pins_mut(&self.uv) {
            for corner in self.corners.iter() {
                pins[corner.corner.index()] = self.pinned[corner.place.index()];
            }
        }
    }

    /// The edges of the mesh that are picked here on either side.
    pub(crate) fn picked_edges(&self) -> BTreeSet<EdgeId> {
        let corners = self.corners.iter();
        corners
            .filter(|corner| self.flat.is_edge_selected(corner.side))
            .map(|corner| corner.edge)
            .collect()
    }

    /// Picks what is picked on the mesh.
    pub(crate) fn pick_like(&mut self, mesh: &EditMesh) {
        let mode = mesh.select_mode();
        self.flat.set_select_mode(mode);
        self.flat.select_all(SelectAction::Deselect);
        if mode == SelectMode::FACE {
            for face in mesh.faces().filter(|&face| mesh.is_face_selected(face)) {
                self.flat.select_face(face, true);
            }
            return;
        }
        for corner in self.corners.iter() {
            if mode.contains(SelectMode::VERT)
                && mesh.is_vert_selected(mesh.loop_vert(corner.corner))
            {
                self.flat.select_vert(corner.place, true);
            }
            if mode.contains(SelectMode::EDGE) && mesh.is_edge_selected(corner.edge) {
                self.flat.select_edge(corner.side, true);
            }
        }
        self.flat.select_mode_flush();
    }

    /// Picks on the mesh what is picked here.
    pub(crate) fn give_picks(&self, mesh: &mut EditMesh) {
        let mode = self.flat.select_mode();
        mesh.set_select_mode(mode);
        mesh.select_all(SelectAction::Deselect);
        if mode == SelectMode::FACE {
            let faces: Vec<FaceId> = self
                .flat
                .faces()
                .filter(|&face| self.flat.is_face_selected(face))
                .collect();
            for face in faces {
                mesh.select_face(face, true);
            }
            return;
        }
        for corner in self.corners.iter() {
            if mode.contains(SelectMode::VERT) && self.flat.is_vert_selected(corner.place) {
                mesh.select_vert(mesh.loop_vert(corner.corner), true);
            }
            if mode.contains(SelectMode::EDGE) && self.flat.is_edge_selected(corner.side) {
                mesh.select_edge(corner.edge, true);
            }
        }
        mesh.select_mode_flush();
    }
}
