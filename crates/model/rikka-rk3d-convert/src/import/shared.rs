use glam::Vec3;
use rikka_rk3d::{Document, Mesh, Part};
use rikka_spatial::PointTree;
use rustc_hash::FxHashSet;

const SAME_PLACE: f32 = 2e-4;

pub(super) struct BodyFaces {
    points: PointTree,
    places: Vec<u32>,
    faces: FxHashSet<Vec<u32>>,
}

fn corners(mesh: &Mesh, face: usize) -> impl Iterator<Item = usize> {
    let corners = mesh.corners[mesh.face_corners(face)].iter();
    corners.map(|&point| point as usize)
}

impl BodyFaces {
    pub(super) fn of(document: &Document) -> BodyFaces {
        let meshes = || document.body.parts.values().map(|part| &part.mesh);
        let points = PointTree::new(meshes().flat_map(|mesh| mesh.positions.iter().copied()));
        let places = points.find_duplicates(SAME_PLACE).into_targets();
        let mut faces = FxHashSet::default();
        let mut first = 0;
        for mesh in meshes() {
            for face in 0..mesh.face_count() {
                let mut face: Vec<u32> = corners(mesh, face)
                    .map(|point| places[first + point])
                    .collect();
                face.sort_unstable();
                faces.insert(face);
            }
            first += mesh.positions.len();
        }
        BodyFaces {
            points,
            places,
            faces,
        }
    }

    fn place(&self, at: Vec3) -> Option<u32> {
        let nearest = self.points.nearest(at)?;
        (nearest.distance <= SAME_PLACE).then(|| self.places[nearest.index as usize])
    }

    pub(super) fn shared(&self, mesh: &Mesh) -> Vec<bool> {
        let places: Vec<Option<u32>> = mesh.positions.iter().map(|&at| self.place(at)).collect();
        (0..mesh.face_count())
            .map(|face| {
                let face: Option<Vec<u32>> =
                    corners(mesh, face).map(|point| places[point]).collect();
                face.is_some_and(|mut face| {
                    face.sort_unstable();
                    self.faces.contains(&face)
                })
            })
            .collect()
    }
}

pub(super) fn connected_to(mesh: &Mesh, marked: &[bool]) -> Vec<bool> {
    let components = mesh.to_polymesh().face_components();
    let mut has_marked = vec![false; components.count];
    for (component, marked) in components.ids.iter().zip(marked) {
        has_marked[*component as usize] |= marked;
    }
    let components = components.ids.iter();
    components
        .map(|component| has_marked[*component as usize])
        .collect()
}

pub(super) fn keep_faces(part: &mut Part, keeps: &[bool]) {
    let mesh = &part.mesh;
    let kept: FxHashSet<u32> = mesh
        .faces
        .iter()
        .zip(keeps)
        .filter_map(|(&face, &keeps)| keeps.then_some(face))
        .collect();
    let mut mesh = mesh
        .with_faces(|face| kept.contains(&face))
        .without_unused();
    let shown: Vec<u16> = (0..mesh.face_count())
        .map(|face| mesh.face_materials.get(face).copied().unwrap_or(0))
        .collect();
    let mut used = shown.clone();
    used.sort_unstable();
    used.dedup();
    mesh.face_materials = match used.len() > 1 {
        true => {
            let slots = shown.iter();
            let slots = slots.map(|slot| used.binary_search(slot).unwrap_or(0) as u16);
            slots.collect::<Vec<u16>>().into()
        }
        false => Vec::new().into(),
    };
    part.mesh = mesh;
    let mut slots = 0u16..;
    part.definition.materials.retain(|_| {
        let slot = slots.next();
        slot.is_some_and(|slot| used.binary_search(&slot).is_ok())
    });
}
