use std::ops::Range;

use glam::Vec3;
use rikka_polymesh::{Domain, ElementId, FACE_ID, Polymesh};
use smallvec::{SmallVec, smallvec};

/// A corner of a face that is being added, with the corners its data comes from.
#[derive(Clone, Debug)]
pub struct NewCorner {
    pub point: u32,
    from: SmallVec<[(u32, f32); 2]>,
}

impl NewCorner {
    #[must_use]
    pub fn at(point: u32) -> NewCorner {
        NewCorner {
            point,
            from: SmallVec::new(),
        }
    }

    #[must_use]
    pub fn like(point: u32, corner: usize) -> NewCorner {
        NewCorner {
            point,
            from: smallvec![(corner as u32, 1.0)],
        }
    }

    #[must_use]
    pub fn between(point: u32, first: usize, second: usize, share: f32) -> NewCorner {
        NewCorner {
            point,
            from: smallvec![(first as u32, 1.0 - share), (second as u32, share)],
        }
    }
}

#[derive(Debug)]
struct AddedFace {
    like: Option<u32>,
    id: ElementId,
    corners: Vec<NewCorner>,
}

/// An edit of a mesh that swaps faces for others. Indices stay those of the mesh it began with
/// until [`Rework::finish`].
#[derive(Debug)]
pub struct Rework {
    mesh: Polymesh,
    removed: Vec<bool>,
    added: Vec<AddedFace>,
    was_loose: Vec<bool>,
}

/// What came out of a [`Rework`].
#[derive(Clone, Debug)]
pub struct Reworked {
    pub mesh: Polymesh,
    /// The added faces, in the order they were added.
    pub added: Range<u32>,
}

impl Rework {
    #[must_use]
    pub fn new(mesh: Polymesh) -> Rework {
        Rework {
            removed: vec![false; mesh.face_count()],
            added: Vec::new(),
            was_loose: mesh.loose_points(),
            mesh,
        }
    }

    #[must_use]
    pub fn mesh(&self) -> &Polymesh {
        &self.mesh
    }

    /// A copy of a point, moved to `position`.
    pub fn point_like(&mut self, from: u32, position: Vec3) -> u32 {
        let index = self.mesh.push_copy(Domain::Point, from as usize) as u32;
        self.move_point(index, position);
        index
    }

    /// A point whose place and data are mixed from others.
    pub fn point_between(&mut self, sources: &[(u32, f32)]) -> u32 {
        self.mesh.push_interpolated(Domain::Point, sources) as u32
    }

    /// Moves a point and every morph of it along.
    pub fn move_point(&mut self, point: u32, position: Vec3) {
        let at = point as usize;
        let offset = position - self.mesh.positions[at];
        self.mesh.positions[at] = position;
        for key in &mut self.mesh.shape_keys.keys {
            key.positions[at] += offset;
        }
    }

    /// Hangs a corner of a face that stays on another point.
    pub fn retarget(&mut self, corner: usize, point: u32) {
        self.mesh.corner_verts[corner] = point;
    }

    pub fn remove_face(&mut self, face: usize) {
        self.removed[face] = true;
    }

    pub fn add_face(&mut self, like: Option<usize>, corners: Vec<NewCorner>) {
        self.added.push(AddedFace {
            like: like.map(|face| face as u32),
            id: ElementId::NONE,
            corners,
        });
    }

    /// Puts another polygon in the place of a face, which keeps its id.
    pub fn replace_face(&mut self, face: usize, corners: Vec<NewCorner>) {
        self.remove_face(face);
        let id = self
            .mesh
            .attributes
            .values::<ElementId>(FACE_ID, Domain::Face)
            .map_or(ElementId::NONE, |ids| ids[face]);
        self.added.push(AddedFace {
            like: Some(face as u32),
            id,
            corners,
        });
    }

    #[must_use]
    pub fn finish(self) -> Reworked {
        let Rework {
            mut mesh,
            removed,
            added,
            mut was_loose,
        } = self;
        let loose_edges = mesh.loose_edges();
        let first_added = removed.iter().filter(|removed| !**removed).count() as u32;
        let added_count = added.len() as u32;
        for face in added {
            let index = mesh.face_count();
            match face.like {
                Some(like) => {
                    mesh.attributes.push_copy(Domain::Face, like as usize);
                }
                None => mesh.attributes.resize(Domain::Face, index + 1),
            }
            if let Some(ids) = mesh
                .attributes
                .values_mut::<ElementId>(FACE_ID, Domain::Face)
            {
                ids[index] = face.id;
            }
            for corner in &face.corners {
                let at = mesh.corner_count();
                match corner.from.is_empty() {
                    true => mesh.resize(Domain::Corner, at + 1),
                    false => {
                        mesh.push_interpolated(Domain::Corner, &corner.from);
                    }
                }
                mesh.corner_verts[at] = corner.point;
                mesh.corner_edges[at] = u32::MAX;
            }
            mesh.face_offsets.push(mesh.corner_count() as u32);
        }
        let corners: Vec<u32> = (0..mesh.corner_count() as u32).collect();
        let kept: Vec<(u32, Range<usize>)> = (0..mesh.face_count())
            .filter(|&face| removed.get(face) != Some(&true))
            .map(|face| (face as u32, mesh.face(face)))
            .collect();
        mesh.rebuild_faces(
            kept.iter()
                .map(|(face, range)| (*face, &corners[range.clone()])),
        );
        drop_unused_edges(&mut mesh, &loose_edges);
        was_loose.resize(mesh.point_count(), false);
        drop_unused_points(&mut mesh, &was_loose);
        Reworked {
            mesh,
            added: first_added..first_added + added_count,
        }
    }
}

fn drop_unused_edges(mesh: &mut Polymesh, were_loose: &[bool]) {
    let loose = mesh.loose_edges();
    let kept: Vec<u32> = (0..mesh.edge_count() as u32)
        .filter(|&edge| {
            !loose[edge as usize] || were_loose.get(edge as usize).copied().unwrap_or(false)
        })
        .collect();
    if kept.len() == mesh.edge_count() {
        return;
    }
    let places = places(mesh.edge_count(), &kept);
    mesh.gather(Domain::Edge, &kept);
    for edge in &mut mesh.corner_edges {
        *edge = places[*edge as usize].unwrap_or(0);
    }
}

fn drop_unused_points(mesh: &mut Polymesh, were_loose: &[bool]) {
    let loose = mesh.loose_points();
    let kept: Vec<u32> = (0..mesh.point_count() as u32)
        .filter(|&point| !loose[point as usize] || were_loose[point as usize])
        .collect();
    if kept.len() == mesh.point_count() {
        return;
    }
    let places = places(mesh.point_count(), &kept);
    mesh.gather(Domain::Point, &kept);
    let place = |point: &mut u32| *point = places[*point as usize].unwrap_or(0);
    mesh.corner_verts.iter_mut().for_each(place);
    mesh.edges.iter_mut().flatten().for_each(place);
}

fn places(count: usize, kept: &[u32]) -> Vec<Option<u32>> {
    let mut places = vec![None; count];
    for (place, &index) in kept.iter().enumerate() {
        places[index as usize] = Some(place as u32);
    }
    places
}
