use glam::{Vec2, Vec3};
use rikka_model_core::Bounds;
use rikka_spatial::{FillRule, point_in_polygon};

use crate::ids::{EdgeId, FaceId, LoopId, VertId};
use crate::math::{AxisProjection, angle_normalized, angle_three, normalize};
use crate::mesh::EditMesh;
use crate::tessellate::FaceTriangulator;

impl EditMesh {
    #[must_use]
    pub fn bounds(&self) -> Bounds {
        Bounds::from_points(self.verts().map(|vert| self.position(vert)))
    }

    #[must_use]
    pub fn edge_length(&self, edge: EdgeId) -> f32 {
        let [a, b] = self.edge_verts(edge);
        self.position(a).distance(self.position(b))
    }

    #[must_use]
    pub fn edge_length_squared(&self, edge: EdgeId) -> f32 {
        let [a, b] = self.edge_verts(edge);
        self.position(a).distance_squared(self.position(b))
    }

    #[must_use]
    pub fn edge_face_angle(&self, edge: EdgeId) -> Option<f32> {
        let (a, b) = self.edge_loop_pair(edge)?;
        Some(angle_normalized(
            self.face_normal(self.loop_face(a)),
            self.face_normal(self.loop_face(b)),
        ))
    }

    #[must_use]
    pub fn edge_face_angle_signed(&self, edge: EdgeId) -> Option<f32> {
        let angle = self.edge_face_angle(edge)?;
        Some(match self.is_edge_convex(edge) {
            true => angle,
            false => -angle,
        })
    }

    #[must_use]
    pub fn vert_edge_angle(&self, vert: VertId) -> Option<f32> {
        let (a, b) = self.vert_edge_pair(vert)?;
        let first = self.edge_other_vert(a, vert)?;
        let second = self.edge_other_vert(b, vert)?;
        Some(
            std::f32::consts::PI
                - angle_three(
                    self.position(first),
                    self.position(vert),
                    self.position(second),
                ),
        )
    }

    #[must_use]
    pub fn face_area(&self, face: FaceId) -> f32 {
        self.face_newell(face).length() * 0.5
    }

    #[must_use]
    pub fn face_center_median(&self, face: FaceId) -> Vec3 {
        let mut sum = Vec3::ZERO;
        let mut count = 0;
        for vert in self.face_verts(face) {
            sum += self.position(vert);
            count += 1;
        }
        sum / count.max(1) as f32
    }

    #[must_use]
    pub fn face_center_bounds(&self, face: FaceId) -> Vec3 {
        let mut min = Vec3::splat(f32::MAX);
        let mut max = Vec3::splat(f32::MIN);
        for vert in self.face_verts(face) {
            min = min.min(self.position(vert));
            max = max.max(self.position(vert));
        }
        (min + max) * 0.5
    }

    #[must_use]
    pub fn face_center_median_weighted(&self, face: FaceId) -> Vec3 {
        let first = self.face_first_loop(face);
        let mut previous_length = self
            .position(self.loop_vert(self.loop_prev(first)))
            .distance(self.position(self.loop_vert(first)));
        let mut sum = Vec3::ZERO;
        let mut total = 0.0;
        for lp in self.face_loops(face) {
            let here = self.position(self.loop_vert(lp));
            let length = here.distance(self.position(self.loop_next_vert(lp)));
            let weight = length + previous_length;
            sum += here * weight;
            total += weight;
            previous_length = length;
        }
        match total != 0.0 {
            true => sum / total,
            false => sum,
        }
    }

    #[must_use]
    pub fn face_longest_loop(&self, face: FaceId) -> LoopId {
        let mut best = self.face_first_loop(face);
        let mut longest = 0.0;
        for lp in self.face_loops(face) {
            let length = self
                .position(self.loop_vert(lp))
                .distance_squared(self.position(self.loop_next_vert(lp)));
            if length >= longest {
                best = lp;
                longest = length;
            }
        }
        best
    }

    pub(crate) fn calc_face_tangent_auto(&self, face: FaceId) -> Vec3 {
        match self.face_len(face) {
            3 => {
                let verts = self.face_verts_vec(face);
                let index = self.unique_triangle_edge(&verts);
                normalize(self.position(verts[index]) - self.position(verts[(index + 1) % 3]))
            }
            4 => self.quad_edge_pair_tangent(face),
            _ => self.tangent_from_edge(face),
        }
    }

    fn unique_triangle_edge(&self, verts: &[VertId]) -> usize {
        let at = |index: usize| self.position(verts[index]);
        let lengths = [
            at(0).distance(at(1)),
            at(1).distance(at(2)),
            at(2).distance(at(0)),
        ];
        let differences = [
            (lengths[1] - lengths[2]).abs(),
            (lengths[2] - lengths[0]).abs(),
            (lengths[0] - lengths[1]).abs(),
        ];
        let mut order = [0usize, 1, 2];
        let swap = |order: &mut [usize; 3], a: usize, b: usize| {
            if differences[order[a]] > differences[order[b]] {
                order.swap(a, b);
            }
        };
        swap(&mut order, 0, 1);
        swap(&mut order, 1, 2);
        swap(&mut order, 0, 1);
        order[0]
    }

    fn tangent_from_edge(&self, face: FaceId) -> Vec3 {
        let longest = self.face_longest_loop(face);
        normalize(
            self.position(self.loop_vert(longest)) - self.position(self.loop_next_vert(longest)),
        )
    }

    fn quad_edge_pair_tangent(&self, face: FaceId) -> Vec3 {
        let verts = self.face_verts_vec(face);
        let at = |index: usize| self.position(verts[index]);
        let first = (at(3) - at(2)) + (at(0) - at(1));
        let second = (at(0) - at(3)) + (at(1) - at(2));
        match first.length_squared() < second.length_squared() {
            true => normalize(second),
            false => normalize(first),
        }
    }

    #[must_use]
    pub fn is_point_in_face(&self, face: FaceId, point: Vec3) -> bool {
        let projection = AxisProjection::new(self.face_normal(face));
        let polygon: Vec<Vec2> = self
            .face_verts(face)
            .map(|vert| projection.project(self.position(vert)))
            .collect();
        point_in_polygon(projection.project(point), &polygon, FillRule::EvenOdd)
    }

    #[must_use]
    pub fn volume(&self, signed: bool) -> f64 {
        let mut volume = 0.0f64;
        let mut triangles = Vec::new();
        let mut triangulator = FaceTriangulator::new();
        for face in self.faces() {
            triangles.clear();
            triangulator.triangulate(self, face, false, &mut triangles);
            for triangle in &triangles {
                let [a, b, c] = triangle.map(|lp| self.position(self.loop_vert(lp)).as_dvec3());
                volume += a.dot(b.cross(c));
            }
        }
        volume /= 6.0;
        match signed {
            true => volume,
            false => volume.abs(),
        }
    }
}
