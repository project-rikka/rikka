use std::collections::BTreeSet;

use rustc_hash::FxHashSet;

use crate::digest::{Digest, Hasher};
use crate::document::{Approval, Document};
use crate::key::Key;
use crate::mesh::Mesh;
use crate::reference::{PartRef, Selected, Selection};

/// Whether the decision of an [`Approval`] still stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ApprovalState {
    /// The subjects are exactly as they were.
    Current,
    /// The shape, the weights or the faces of a subject changed.
    Outdated,
    /// A subject, the outfit or the pose is gone.
    Orphaned,
}

impl Document {
    #[must_use]
    pub fn approval_state(&self, approval: &Approval) -> ApprovalState {
        let has_pose = approval
            .pose
            .as_ref()
            .is_none_or(|pose| self.poses.contains_key(pose));
        let digest = self
            .geometry_digest(
                &approval.subjects,
                approval.outfit.as_ref(),
                approval.level.as_ref(),
            )
            .filter(|_| has_pose);
        match digest {
            None => ApprovalState::Orphaned,
            Some(digest) if digest == approval.basis => ApprovalState::Current,
            Some(_) => ApprovalState::Outdated,
        }
    }

    /// Hashes the ids, faces, positions and weights of the selected surfaces. It is `None`
    /// when one of them does not exist.
    #[must_use]
    pub fn geometry_digest(
        &self,
        subjects: &BTreeSet<Selection>,
        outfit: Option<&Key>,
        level: Option<&Key>,
    ) -> Option<Digest> {
        let worn = self.resolve(outfit).ok()?;
        let mut hasher = Hasher::new();
        for subject in subjects {
            let parts: Vec<PartRef> = match &subject.selected {
                Selected::Local => return None,
                Selected::Part(part) => vec![part.clone()],
                Selected::Slot(slot) => worn
                    .parts
                    .keys()
                    .filter(|part| {
                        self.part(part)
                            .is_some_and(|held| held.definition.slot == *slot)
                    })
                    .cloned()
                    .collect(),
            };
            if parts.is_empty() {
                return None;
            }
            for place in parts {
                let part = self.part(&place)?;
                let mesh = match level {
                    Some(level) => part.levels.get(level).unwrap_or(&part.mesh),
                    None => &part.mesh,
                };
                let faces = match &subject.region {
                    Some(region) => mesh.regions.get(region)?.faces.to_vec(),
                    None => mesh.faces.to_vec(),
                };
                hasher = surface(hasher.field(place.to_string().as_bytes()), mesh, &faces);
            }
        }
        Some(hasher.finish())
    }
}

fn surface(hasher: Hasher, mesh: &Mesh, faces: &[u32]) -> Hasher {
    let mut bytes = Vec::new();
    let mut points = FxHashSet::default();
    for face in faces.iter().filter_map(|&id| mesh.face_index(id)) {
        bytes.extend(mesh.faces[face].to_le_bytes());
        for &point in &mesh.corners[mesh.face_corners(face)] {
            bytes.extend(mesh.points[point as usize].to_le_bytes());
            points.insert(point as usize);
        }
    }
    let mut points: Vec<usize> = points.into_iter().collect();
    points.sort_unstable();
    let mut hasher = hasher.field(&bytes);
    bytes.clear();
    for &point in &points {
        bytes.extend(bytemuck::bytes_of(&mesh.positions[point]));
    }
    hasher = hasher.field(&bytes);
    if let Some(weights) = &mesh.weights {
        for &point in &points {
            let mut row: Vec<(String, f32)> = weights
                .row(point)
                .map(|(joint, weight)| (weights.joints[joint as usize].to_string(), weight))
                .collect();
            row.sort_unstable_by(|(one, _), (other, _)| one.cmp(other));
            for (joint, weight) in row {
                hasher = hasher.field(joint.as_bytes()).field(&weight.to_le_bytes());
            }
        }
    }
    hasher
}
