use crate::ids::{EdgeId, FaceId, LoopId, NONE, VertId};
use crate::mesh::EditMesh;

impl EditMesh {
    #[must_use]
    pub fn vert_edge_count(&self, vert: VertId) -> usize {
        self.vert_edges(vert).count()
    }

    #[must_use]
    pub fn vert_edge_count_at_most(&self, vert: VertId, limit: usize) -> usize {
        self.vert_edges(vert).take(limit).count()
    }

    #[must_use]
    pub fn vert_face_count(&self, vert: VertId) -> usize {
        self.vert_loops(vert).count()
    }

    #[must_use]
    pub fn vert_face_count_at_most(&self, vert: VertId, limit: usize) -> usize {
        self.vert_loops(vert).take(limit).count()
    }

    #[must_use]
    pub fn edge_face_count(&self, edge: EdgeId) -> usize {
        self.edge_loops(edge).count()
    }

    #[must_use]
    pub fn edge_face_count_at_most(&self, edge: EdgeId, limit: usize) -> usize {
        self.edge_loops(edge).take(limit).count()
    }

    #[must_use]
    pub fn is_vert_loose(&self, vert: VertId) -> bool {
        self.verts.records[vert.index()].edge == NONE
    }

    #[must_use]
    pub fn is_vert_edge_pair(&self, vert: VertId) -> bool {
        self.vert_edge_count_at_most(vert, 3) == 2
    }

    #[must_use]
    pub fn vert_edge_pair(&self, vert: VertId) -> Option<(EdgeId, EdgeId)> {
        let first = self.vert_first_edge(vert)?;
        let second = self.disk_next(first, vert);
        (second != first && self.disk_next(second, vert) == first).then_some((first, second))
    }

    #[must_use]
    pub fn is_edge_wire(&self, edge: EdgeId) -> bool {
        self.edges.records[edge.index()].first_loop == NONE
    }

    #[must_use]
    pub fn is_edge_boundary(&self, edge: EdgeId) -> bool {
        let lp = self.edges.records[edge.index()].first_loop;
        lp != NONE && self.loops.records[lp as usize].radial_next == lp
    }

    #[must_use]
    pub fn is_edge_manifold(&self, edge: EdgeId) -> bool {
        let lp = self.edges.records[edge.index()].first_loop;
        if lp == NONE {
            return false;
        }
        let next = self.loops.records[lp as usize].radial_next;
        next != lp && self.loops.records[next as usize].radial_next == lp
    }

    #[must_use]
    pub fn is_edge_contiguous(&self, edge: EdgeId) -> bool {
        match self.edge_loop_pair(edge) {
            Some((a, b)) => self.loop_vert(a) != self.loop_vert(b),
            None => false,
        }
    }

    #[must_use]
    pub fn is_edge_convex(&self, edge: EdgeId) -> bool {
        let Some((a, b)) = self.edge_loop_pair(edge) else {
            return true;
        };
        let normal_a = self.face_normal(self.loop_face(a));
        let normal_b = self.face_normal(self.loop_face(b));
        if normal_a == normal_b {
            return true;
        }
        let cross = normal_a.cross(normal_b);
        let along = self.position(self.loop_next_vert(a)) - self.position(self.loop_vert(a));
        along.dot(cross) > 0.0
    }

    #[must_use]
    pub fn is_vert_manifold(&self, vert: VertId) -> bool {
        let Some(first_edge) = self.vert_first_edge(vert) else {
            return false;
        };
        let mut loop_count = 0;
        let mut boundaries = 0;
        let mut start = self.edges.records[first_edge.index()].first_loop;
        for edge in self.vert_edges(vert) {
            let lp = self.edges.records[edge.index()].first_loop;
            if lp == NONE {
                return false;
            }
            let radial = self.loops.records[lp as usize].radial_next;
            if lp != self.loops.records[radial as usize].radial_next {
                return false;
            }
            if self.loops.records[lp as usize].vert == vert.0 {
                loop_count += 1;
            }
            if radial != lp {
                if self.loops.records[radial as usize].vert == vert.0 {
                    loop_count += 1;
                }
            } else {
                start = lp;
                boundaries += 1;
                if boundaries == 3 {
                    return false;
                }
            }
        }
        let start = LoopId(start);
        let mut step_edge = self.loop_edge(start);
        let first = match self.loop_vert(start) == vert {
            true => start,
            false => self.loop_next(start),
        };
        let mut region = 0;
        let mut current = Some(first);
        while let Some(lp) = current {
            region += 1;
            current = self.vert_step_fan_loop(lp, &mut step_edge);
            if current == Some(first) {
                break;
            }
        }
        loop_count == region
    }

    #[must_use]
    pub fn vert_step_fan_loop(&self, lp: LoopId, step_edge: &mut EdgeId) -> Option<LoopId> {
        let previous = *step_edge;
        let next = if self.loop_edge(lp) == previous {
            self.loop_edge(self.loop_prev(lp))
        } else if self.loop_edge(self.loop_prev(lp)) == previous {
            self.loop_edge(lp)
        } else {
            return None;
        };
        if !self.is_edge_manifold(next) {
            return None;
        }
        *step_edge = next;
        self.edge_other_loop(next, lp)
    }

    #[must_use]
    pub fn edge_other_loop(&self, edge: EdgeId, lp: LoopId) -> Option<LoopId> {
        let base = match self.loop_edge(lp) == edge {
            true => lp,
            false => self.loop_prev(lp),
        };
        let other = self.loop_radial_next(base);
        if other == base {
            return None;
        }
        let vert = self.loop_vert(lp);
        if self.loop_vert(other) == vert {
            Some(other)
        } else if self.loop_next_vert(other) == vert {
            Some(self.loop_next(other))
        } else {
            None
        }
    }

    #[must_use]
    pub fn face_other_vert_loop(
        &self,
        face: FaceId,
        previous: VertId,
        vert: VertId,
    ) -> Option<LoopId> {
        let lp = self.face_vert_share_loop(face, vert)?;
        if self.loop_vert(self.loop_prev(lp)) == previous {
            Some(self.loop_next(lp))
        } else if self.loop_next_vert(lp) == previous {
            Some(self.loop_prev(lp))
        } else {
            None
        }
    }

    #[must_use]
    pub fn loop_other_edge_loop(&self, lp: LoopId, vert: VertId) -> LoopId {
        match self.loop_vert(lp) == vert {
            true => self.loop_prev(lp),
            false => self.loop_next(lp),
        }
    }

    #[must_use]
    pub fn face_vert_share_loop(&self, face: FaceId, vert: VertId) -> Option<LoopId> {
        self.face_loops(face).find(|&lp| self.loop_vert(lp) == vert)
    }

    #[must_use]
    pub fn face_edge_share_loop(&self, face: FaceId, edge: EdgeId) -> Option<LoopId> {
        self.edge_loops(edge).find(|&lp| self.loop_face(lp) == face)
    }

    #[must_use]
    pub fn is_vert_in_face(&self, vert: VertId, face: FaceId) -> bool {
        self.face_vert_share_loop(face, vert).is_some()
    }

    #[must_use]
    pub fn is_edge_in_face(&self, edge: EdgeId, face: FaceId) -> bool {
        self.face_edge_share_loop(face, edge).is_some()
    }

    #[must_use]
    pub fn is_loop_adjacent(&self, a: LoopId, b: LoopId) -> bool {
        self.loop_face(a) == self.loop_face(b) && (self.loop_next(a) == b || self.loop_prev(a) == b)
    }

    #[must_use]
    pub fn edge_loop_pair(&self, edge: EdgeId) -> Option<(LoopId, LoopId)> {
        let first = self.edge_first_loop(edge)?;
        let second = self.loop_radial_next(first);
        (second != first && self.loop_radial_next(second) == first).then_some((first, second))
    }

    #[must_use]
    pub fn edge_face_pair(&self, edge: EdgeId) -> Option<(FaceId, FaceId)> {
        self.edge_loop_pair(edge)
            .map(|(a, b)| (self.loop_face(a), self.loop_face(b)))
    }

    #[must_use]
    pub fn edge_share_vert(&self, a: EdgeId, b: EdgeId) -> Option<VertId> {
        let [a0, a1] = self.edge_verts(a);
        let pair = self.edge_verts(b);
        if pair.contains(&a0) {
            Some(a0)
        } else if pair.contains(&a1) {
            Some(a1)
        } else {
            None
        }
    }

    #[must_use]
    pub fn edge_share_face(&self, a: EdgeId, b: EdgeId) -> Option<FaceId> {
        self.edge_faces(a)
            .find(|&face| self.is_edge_in_face(b, face))
    }

    #[must_use]
    pub fn vert_pair_shares_face(&self, a: VertId, b: VertId) -> bool {
        self.vert_faces(a).any(|face| self.is_vert_in_face(b, face))
    }
}
