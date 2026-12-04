use std::collections::BTreeSet;
use std::f32::consts::PI;

use glam::{Mat3, Mat4, Vec3, Vec4};
use rikka_polymesh::Domain;

use crate::ids::FaceId;
use crate::math::newell_from;
use crate::math::{angle_normalized, angle_vectors, normalize};
use crate::mesh::EditMesh;
use crate::select_ops::Compare;

const FREESTYLE_FACE: &str = "freestyle_face";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimilarFace {
    Material,
    Area,
    Sides,
    Perimeter,
    Normal,
    Coplanar,
    Smooth,
    Freestyle,
}

fn compare_int(delta: i64, compare: Compare) -> bool {
    match compare {
        Compare::Equal => delta == 0,
        Compare::NotEqual => delta != 0,
        Compare::Greater => delta > 0,
        Compare::Less => delta < 0,
    }
}

fn compare_float(delta: f32, threshold: f32, compare: Compare) -> bool {
    match compare {
        Compare::Equal => delta.abs() <= threshold,
        Compare::NotEqual => delta.abs() > threshold,
        Compare::Greater => delta + threshold >= 0.0,
        Compare::Less => delta - threshold <= 0.0,
    }
}

fn compare_float_set(values: &[f32], value: f32, threshold: f32, compare: Compare) -> bool {
    let reference = match compare {
        Compare::Equal | Compare::NotEqual => values
            .iter()
            .copied()
            .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs())),
        Compare::Greater => values.iter().copied().min_by(f32::total_cmp),
        Compare::Less => values.iter().copied().max_by(f32::total_cmp),
    };
    reference.is_some_and(|reference| compare_float(value - reference, threshold, compare))
}

fn nearest_angle(values: &[Vec3], value: Vec3) -> Option<f32> {
    values
        .iter()
        .min_by(|a, b| {
            a.distance_squared(value)
                .total_cmp(&b.distance_squared(value))
        })
        .map(|&nearest| angle_normalized(value, nearest))
}

#[derive(Clone, Debug, PartialEq)]
pub enum SimilarValue {
    Count(i64),
    Scalar(f32),
    Direction(Vec3),
    Plane(Vec4),
    Flag(bool),
    Material(i32),
    Groups(Vec<String>),
}

struct Space {
    matrix: Mat4,
    normal: Mat3,
    identity: bool,
}

impl Space {
    fn new(matrix: &Mat4) -> Space {
        Space {
            matrix: *matrix,
            normal: Mat3::from_mat4(*matrix).inverse().transpose(),
            identity: *matrix == Mat4::IDENTITY,
        }
    }

    fn point(&self, point: Vec3) -> Vec3 {
        match self.identity {
            true => point,
            false => self.matrix.transform_point3(point),
        }
    }

    fn normal(&self, normal: Vec3) -> Vec3 {
        match self.identity {
            true => normal,
            false => normalize(self.normal * normal),
        }
    }
}

fn counts(references: &[SimilarValue]) -> BTreeSet<i64> {
    references
        .iter()
        .filter_map(|value| match value {
            SimilarValue::Count(count) => Some(*count),
            _ => None,
        })
        .collect()
}

fn scalars(references: &[SimilarValue]) -> Vec<f32> {
    references
        .iter()
        .filter_map(|value| match value {
            SimilarValue::Scalar(scalar) => Some(*scalar),
            _ => None,
        })
        .collect()
}

fn directions(references: &[SimilarValue]) -> Vec<Vec3> {
    references
        .iter()
        .filter_map(|value| match value {
            SimilarValue::Direction(direction) => Some(*direction),
            _ => None,
        })
        .collect()
}

fn flags(references: &[SimilarValue]) -> BTreeSet<bool> {
    references
        .iter()
        .filter_map(|value| match value {
            SimilarValue::Flag(flag) => Some(*flag),
            _ => None,
        })
        .collect()
}

impl EditMesh {
    fn bool_attribute(&self, name: &str, domain: Domain, index: usize) -> bool {
        self.attribute::<bool>(name, domain)
            .is_some_and(|values| values[index])
    }

    #[must_use]
    pub fn similar_face_value(
        &self,
        face: FaceId,
        kind: SimilarFace,
        matrix: &Mat4,
    ) -> SimilarValue {
        let space = Space::new(matrix);
        let corners: Vec<Vec3> = self
            .face_verts(face)
            .map(|vert| space.point(self.position(vert)))
            .collect();
        match kind {
            SimilarFace::Material => SimilarValue::Material(self.face_material(face)),
            SimilarFace::Area => SimilarValue::Scalar(
                newell_from(corners[corners.len() - 1], corners.iter().copied()).length() * 0.5,
            ),
            SimilarFace::Sides => SimilarValue::Count(self.face_len(face) as i64),
            SimilarFace::Perimeter => SimilarValue::Scalar(
                (0..corners.len())
                    .map(|index| corners[index].distance(corners[(index + 1) % corners.len()]))
                    .sum(),
            ),
            SimilarFace::Normal => {
                SimilarValue::Direction(normalize(space.normal(self.face_normal(face))))
            }
            SimilarFace::Coplanar => {
                let normal = normalize(space.normal(self.face_normal(face)));
                SimilarValue::Plane(normal.extend(-normal.dot(corners[0])))
            }
            SimilarFace::Smooth => SimilarValue::Flag(self.is_face_smooth(face)),
            SimilarFace::Freestyle => {
                SimilarValue::Flag(self.bool_attribute(FREESTYLE_FACE, Domain::Face, face.index()))
            }
        }
    }

    #[must_use]
    pub fn selected_similar_face_values(
        &self,
        kind: SimilarFace,
        matrix: &Mat4,
    ) -> Vec<SimilarValue> {
        self.faces()
            .filter(|&face| self.is_face_selected(face))
            .map(|face| self.similar_face_value(face, kind, matrix))
            .collect()
    }

    pub fn select_similar_faces_matching(
        &mut self,
        kind: SimilarFace,
        compare: Compare,
        threshold: f32,
        references: &[SimilarValue],
        matrix: &Mat4,
    ) -> bool {
        if references.is_empty() {
            return false;
        }
        let radians = threshold * PI;
        let flags = flags(references);
        let values = scalars(references);
        let normals = directions(references);
        let sides = counts(references);
        let planes: Vec<Vec4> = references
            .iter()
            .filter_map(|value| match value {
                SimilarValue::Plane(plane) => Some(*plane),
                _ => None,
            })
            .collect();
        let materials: BTreeSet<i32> = references
            .iter()
            .filter_map(|value| match value {
                SimilarValue::Material(material) => Some(*material),
                _ => None,
            })
            .collect();
        let flag_kind = matches!(kind, SimilarFace::Smooth | SimilarFace::Freestyle);
        let select_all = flag_kind && flags.len() == 2;
        let candidates: Vec<FaceId> = self
            .faces()
            .filter(|&face| !self.is_face_selected(face) && !self.is_face_hidden(face))
            .collect();
        let mut changed = false;
        for face in candidates {
            let hit = select_all
                || match self.similar_face_value(face, kind, matrix) {
                    SimilarValue::Count(count) => sides
                        .iter()
                        .any(|&reference| compare_int(count - reference, compare)),
                    SimilarValue::Material(material) => materials.contains(&material),
                    SimilarValue::Scalar(value) => {
                        compare_float_set(&values, value, threshold, compare)
                    }
                    SimilarValue::Direction(normal) => {
                        nearest_angle(&normals, normal).is_some_and(|angle| angle <= radians)
                    }
                    SimilarValue::Plane(plane) => planes
                        .iter()
                        .min_by(|a, b| {
                            a.distance_squared(plane)
                                .total_cmp(&b.distance_squared(plane))
                        })
                        .is_some_and(|&nearest| {
                            nearest.distance(plane) <= threshold
                                && (plane.w - nearest.w).abs() <= threshold
                                && angle_vectors(plane.truncate(), nearest.truncate()) <= radians
                        }),
                    SimilarValue::Flag(flag) => flags.contains(&flag),
                    SimilarValue::Groups(_) => false,
                };
            if hit {
                self.select_face(face, true);
                changed = true;
            }
        }
        if changed {
            self.select_mode_flush();
        }
        changed
    }
}
