use std::collections::VecDeque;

use bitflags::bitflags;

use crate::ids::{EdgeId, FaceId, VertId};
use crate::mesh::EditMesh;
use crate::sets::IdSet;

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct WalkDelimit: u8 {
        const SEAM = 1;
        const SHARP = 1 << 1;
        const MATERIAL = 1 << 2;
        const LOOP_INNER_CORNERS = 1 << 3;
        const LOOP_OUTER_CORNERS = 1 << 4;
        const LOOP_NGONS = 1 << 5;
        const RING_NGONS = 1 << 6;
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Walk<'a> {
    pub skip_hidden: bool,
    pub delimit: WalkDelimit,
    pub verts: Option<&'a IdSet<VertId>>,
    pub edges: Option<&'a IdSet<EdgeId>>,
    pub faces: Option<&'a IdSet<FaceId>>,
}

impl<'a> Walk<'a> {
    #[must_use]
    pub fn visible() -> Walk<'a> {
        Walk {
            skip_hidden: true,
            ..Walk::default()
        }
    }

    #[must_use]
    pub fn delimit(mut self, delimit: WalkDelimit) -> Walk<'a> {
        self.delimit = delimit;
        self
    }

    fn edge_ok(&self, mesh: &EditMesh, edge: EdgeId) -> bool {
        !(self.skip_hidden && mesh.is_edge_hidden(edge))
            && self.edges.is_none_or(|mask| mask.contains(edge))
    }

    fn face_ok(&self, mesh: &EditMesh, face: FaceId) -> bool {
        !(self.skip_hidden && mesh.is_face_hidden(face))
            && self.faces.is_none_or(|mask| mask.contains(face))
    }
}

struct States<S> {
    queue: VecDeque<S>,
    breadth: bool,
}

impl<S: Copy> States<S> {
    fn new(breadth: bool) -> States<S> {
        States {
            queue: VecDeque::new(),
            breadth,
        }
    }

    fn add(&mut self, state: S) {
        match self.breadth {
            true => self.queue.push_back(state),
            false => self.queue.push_front(state),
        }
    }

    fn remove(&mut self) -> Option<S> {
        self.queue.pop_front()
    }
}

impl EditMesh {
    #[must_use]
    pub fn walk_island(&self, start: FaceId, walk: &Walk, only_manifold: bool) -> Vec<FaceId> {
        if !walk.face_ok(self, start) {
            return Vec::new();
        }
        let mut visited: IdSet<FaceId> = IdSet::new();
        let mut states = States::new(true);
        states.add(start);
        visited.insert(start);
        let mut out = Vec::new();
        while let Some(face) = states.remove() {
            out.push(face);
            for lp in self.face_loops(face) {
                if !walk.edge_ok(self, self.loop_edge(lp)) {
                    continue;
                }
                if only_manifold && self.loop_radial_next(lp) != lp {
                    let count = 1 + self
                        .edge_loops(self.loop_edge(lp))
                        .filter(|&other| other != lp && walk.face_ok(self, self.loop_face(other)))
                        .take(2)
                        .count();
                    if count != 2 {
                        continue;
                    }
                }
                let mut radial = self.loop_radial_next(lp);
                while radial != lp {
                    let other = self.loop_face(radial);
                    if walk.face_ok(self, other) && other != face && !visited.contains(other) {
                        states.add(other);
                        visited.insert(other);
                        break;
                    }
                    radial = self.loop_radial_next(radial);
                }
            }
        }
        out
    }
}
