use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use rikka_model_core::PartSlot;
use rikka_rk3d::{Document, ElementRef, Key, Mesh, MorphShape, Part, PartRef, Result, Scope};

const SWINGS: f32 = 0.05;

/// One worn part as a triangle surface in the space of the model.
#[derive(Clone, Debug)]
pub struct Surface {
    pub place: PartRef,
    pub slot: PartSlot,
    /// Larger is further out.
    pub layer: i32,
    /// By point index of the mesh, with the morphs of the outfit applied.
    pub positions: Vec<Vec3>,
    /// The corners of every triangle that is not hidden.
    pub corners: Vec<[u32; 3]>,
    /// The points of every triangle that is not hidden.
    pub triangles: Vec<[u32; 3]>,
    /// Whether the outfit hides a face.
    pub hidden: Vec<bool>,
}

impl Surface {
    /// Which points a visible face uses.
    #[must_use]
    pub fn shown_points(&self) -> Vec<bool> {
        let mut shown = vec![false; self.positions.len()];
        for point in self.triangles.iter().flatten() {
            shown[*point as usize] = true;
        }
        shown
    }
}

/// Which points of a part hang on bones that swing. Physics moves them out of the way of a pose,
/// so only their place at rest tells anything.
#[must_use]
pub fn swinging(place: &PartRef, part: &Part) -> Vec<bool> {
    let mesh = &part.mesh;
    let home = Scope::Part(place.clone());
    let bones: BTreeSet<ElementRef> = part
        .definition
        .swings
        .iter()
        .flat_map(|swing| &swing.joints)
        .map(|joint| joint.bone.resolved(&home))
        .collect();
    let Some(weights) = mesh.weights.as_ref().filter(|_| !bones.is_empty()) else {
        return vec![false; mesh.point_count()];
    };
    let swings: Vec<bool> = weights
        .joints
        .iter()
        .map(|joint| bones.contains(&joint.resolved(&home)))
        .collect();
    (0..mesh.point_count())
        .map(|point| {
            let held = weights.row(point);
            let share: f32 = held
                .filter(|(joint, _)| swings[usize::from(*joint)])
                .map(|(_, weight)| weight)
                .sum();
            share > SWINGS
        })
        .collect()
}

pub(crate) fn morph_by(mesh: &Mesh, shape: &MorphShape, weight: f32, positions: &mut [Vec3]) {
    for (&id, &delta) in shape.points.iter().zip(shape.positions.iter()) {
        if let Some(point) = mesh.point_index(id) {
            positions[point] += delta * weight;
        }
    }
}

/// Every surface an outfit shows, or the bare body without one.
pub fn worn(document: &Document, outfit: Option<&Key>) -> Result<Vec<Surface>> {
    let resolved = document.resolve(outfit)?;
    let mut morphs: BTreeMap<&PartRef, Vec<(&Key, f32)>> = BTreeMap::new();
    for (morph, value) in &resolved.morphs {
        if let Scope::Part(part) = &morph.scope
            && *value != 0.0
        {
            morphs.entry(part).or_default().push((&morph.key, *value));
        }
    }
    let mut surfaces = Vec::new();
    for (place, worn) in &resolved.parts {
        let Some(part) = document.part(place) else {
            continue;
        };
        let mesh = &part.mesh;
        let mut positions = mesh.positions.to_vec();
        for (key, value) in morphs.get(place).into_iter().flatten() {
            let Some(morph) = mesh.morph(key.as_str()) else {
                continue;
            };
            morph_by(mesh, &morph.shape, *value, &mut positions);
        }
        let mut hidden = vec![false; mesh.face_count()];
        for id in worn.hidden.faces(mesh) {
            if let Some(face) = mesh.face_index(id) {
                hidden[face] = true;
            }
        }
        let all = mesh.triangles();
        let corners: Vec<[u32; 3]> = all
            .corners
            .into_iter()
            .zip(all.faces)
            .filter(|(_, face)| !hidden[*face as usize])
            .map(|(corners, _)| corners)
            .collect();
        surfaces.push(Surface {
            place: place.clone(),
            slot: part.definition.slot,
            layer: part.definition.layer,
            positions,
            triangles: corners
                .iter()
                .map(|corners| corners.map(|corner| mesh.corners[corner as usize]))
                .collect(),
            corners,
            hidden,
        });
    }
    Ok(surfaces)
}
