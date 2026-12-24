use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

use super::{ColorDeltas, CornerDeltas, CornerId, Mesh, MorphShape};
use crate::array::{Array, Element};
use crate::digest::Lineage;

/// The mesh this one was separated from. Ids below the limits mean the same in both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub lineage: Lineage,
    pub next_point_id: u32,
    pub next_face_id: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct IdShift {
    pub(crate) points_from: u32,
    pub(crate) points_by: u32,
    pub(crate) faces_from: u32,
    pub(crate) faces_by: u32,
}

impl IdShift {
    pub(crate) fn point(&self, id: u32) -> u32 {
        match id >= self.points_from {
            true => id + self.points_by,
            false => id,
        }
    }

    pub(crate) fn face(&self, id: u32) -> u32 {
        match id >= self.faces_from {
            true => id + self.faces_by,
            false => id,
        }
    }

    fn corner(&self, [face, point, occurrence]: CornerId) -> CornerId {
        [self.face(face), self.point(point), occurrence]
    }
}

fn map<T: Element>(array: &mut Array<T>, change: impl Fn(T) -> T) {
    if !array.is_empty() {
        for value in array.edit().iter_mut() {
            *value = change(*value);
        }
    }
}

impl Mesh {
    /// A copy for another part: its own lineage, the same ids, and a note of where they came
    /// from.
    #[must_use]
    pub fn separated(&self, lineage: Lineage) -> Mesh {
        Mesh {
            lineage,
            derived_from: Some(Origin {
                lineage: self.lineage,
                next_point_id: self.next_point_id,
                next_face_id: self.next_face_id,
            }),
            ..self.clone()
        }
    }

    /// Whether ids of both meshes may be compared at all.
    #[must_use]
    pub fn is_related(&self, other: &Mesh) -> bool {
        let descends = |one: &Mesh, other: &Mesh| {
            one.derived_from
                .is_some_and(|origin| origin.lineage == other.lineage)
        };
        self.lineage == other.lineage || descends(self, other) || descends(other, self)
    }

    /// Keeps only some faces, by id, and the points, edges and values they need.
    #[must_use]
    pub fn with_faces(&self, keep: impl Fn(u32) -> bool) -> Mesh {
        let faces: Vec<usize> = (0..self.face_count())
            .filter(|&face| keep(self.faces[face]))
            .collect();
        if faces.len() == self.face_count() {
            return self.clone();
        }
        let corners: Vec<usize> = faces
            .iter()
            .flat_map(|&face| self.face_corners(face))
            .collect();
        let mut points: Vec<usize> = corners
            .iter()
            .map(|&corner| self.corners[corner] as usize)
            .collect();
        points.sort_unstable();
        points.dedup();
        let mut renumbered = vec![0; self.point_count()];
        for (new, &old) in points.iter().enumerate() {
            renumbered[old] = new as u32;
        }
        let mut offsets = vec![0];
        for &face in &faces {
            offsets.push(offsets[offsets.len() - 1] + self.face_corners(face).len() as u32);
        }
        let kept_points: FxHashSet<u32> = points.iter().map(|&point| self.points[point]).collect();
        let kept_faces: FxHashSet<u32> = faces.iter().map(|&face| self.faces[face]).collect();
        let edges: Vec<usize> = (0..self.edges.len())
            .filter(|&edge| {
                self.edges[edge]
                    .iter()
                    .all(|point| kept_points.contains(point))
            })
            .collect();
        let kept = Kept {
            points: &points,
            faces: &faces,
            corners: &corners,
            edges: &edges,
            point_ids: &kept_points,
            face_ids: &kept_faces,
        };
        Mesh {
            points: pick(&self.points, &points),
            positions: pick(&self.positions, &points),
            faces: pick(&self.faces, &faces),
            face_offsets: Array::from(offsets),
            corners: corners
                .iter()
                .map(|&corner| renumbered[self.corners[corner] as usize])
                .collect(),
            draw_order: kept.ordered(&self.draw_order, &self.faces),
            face_materials: pick(&self.face_materials, &faces),
            flat_faces: kept.listed_faces(&self.flat_faces),
            edges: pick(&self.edges, &edges),
            edge_flags: pick(&self.edge_flags, &edges),
            normals: pick(&self.normals, &corners),
            uv_maps: self
                .uv_maps
                .iter()
                .map(|map| super::UvMap {
                    values: pick(&map.values, &corners),
                    pins: pick(&map.pins, &corners),
                    ..map.clone()
                })
                .collect(),
            colors: self
                .colors
                .iter()
                .map(|layer| super::ColorLayer {
                    values: pick(&layer.values, kept.of(layer.on)),
                    ..layer.clone()
                })
                .collect(),
            weights: self.weights.as_ref().map(|weights| {
                super::Weights::from_rows(
                    weights.joints.clone(),
                    points.iter().map(|&point| weights.row(point).collect()),
                )
            }),
            skinning: pick(&self.skinning, &points),
            spherical: kept.spherical(&self.spherical),
            outline_scale: pick(&self.outline_scale, &points),
            attributes: self
                .attributes
                .iter()
                .map(|(key, attribute)| (key.clone(), kept.attribute(attribute)))
                .collect(),
            regions: self
                .regions
                .iter()
                .map(|(key, region)| {
                    let region = super::Region {
                        name: region.name.clone(),
                        faces: kept.listed_faces(&region.faces),
                    };
                    (key.clone(), region)
                })
                .collect(),
            morphs: self
                .morphs
                .iter()
                .map(|morph| super::Morph {
                    shape: kept.shape(&morph.shape),
                    between: morph
                        .between
                        .iter()
                        .map(|(key, between)| {
                            let between = super::InBetween {
                                weight: between.weight,
                                shape: kept.shape(&between.shape),
                            };
                            (key.clone(), between)
                        })
                        .collect(),
                    ..morph.clone()
                })
                .collect(),
            ..Mesh::new(self.lineage)
        }
        .settled(self)
    }

    fn settled(mut self, source: &Mesh) -> Mesh {
        self.derived_from = source.derived_from;
        self.next_point_id = source.next_point_id;
        self.next_face_id = source.next_face_id;
        if self.skinning.iter().all(|&code| code == 0) {
            self.skinning = Array::new();
        }
        if self.outline_scale.iter().all(|&scale| scale == 1.0) {
            self.outline_scale = Array::new();
        }
        if self.face_materials.iter().all(|&slot| slot == 0) {
            self.face_materials = Array::new();
        }
        self
    }

    pub(crate) fn shift_ids(&mut self, shift: &IdShift) {
        map(&mut self.points, |id| shift.point(id));
        map(&mut self.faces, |id| shift.face(id));
        map(&mut self.draw_order, |id| shift.face(id));
        map(&mut self.flat_faces, |id| shift.face(id));
        map(&mut self.edges, |edge| edge.map(|id| shift.point(id)));
        map(&mut self.spherical.points, |id| shift.point(id));
        for region in self.regions.values_mut() {
            map(&mut region.faces, |id| shift.face(id));
        }
        for morph in &mut self.morphs {
            shift_shape(&mut morph.shape, shift);
            for between in morph.between.values_mut() {
                shift_shape(&mut between.shape, shift);
            }
        }
        self.next_point_id += shift.points_by;
        self.next_face_id += shift.faces_by;
    }
}

fn shift_shape(shape: &mut MorphShape, shift: &IdShift) {
    map(&mut shape.points, |id| shift.point(id));
    map(&mut shape.normals.corners, |corner| shift.corner(corner));
    for deltas in shape.uvs.values_mut() {
        map(&mut deltas.corners, |corner| shift.corner(corner));
    }
    for deltas in shape.colors.values_mut() {
        match deltas {
            ColorDeltas::Points { points, .. } => map(points, |id| shift.point(id)),
            ColorDeltas::Corners(deltas) => {
                map(&mut deltas.corners, |corner| shift.corner(corner));
            }
        }
    }
}

fn pick<T: Element>(array: &Array<T>, indices: &[usize]) -> Array<T> {
    match array.is_empty() {
        true => Array::new(),
        false => indices.iter().map(|&index| array[index]).collect(),
    }
}

struct Kept<'a> {
    points: &'a [usize],
    faces: &'a [usize],
    corners: &'a [usize],
    edges: &'a [usize],
    point_ids: &'a FxHashSet<u32>,
    face_ids: &'a FxHashSet<u32>,
}

impl Kept<'_> {
    fn of(&self, on: super::ElementKind) -> &[usize] {
        match on {
            super::ElementKind::Point => self.points,
            super::ElementKind::Edge => self.edges,
            super::ElementKind::Face => self.faces,
            super::ElementKind::Corner => self.corners,
        }
    }

    fn listed_faces(&self, ids: &Array<u32>) -> Array<u32> {
        ids.iter()
            .copied()
            .filter(|id| self.face_ids.contains(id))
            .collect()
    }

    fn ordered(&self, order: &Array<u32>, faces: &Array<u32>) -> Array<u32> {
        let order = self.listed_faces(order);
        let is_plain = order.iter().copied().eq(faces
            .iter()
            .copied()
            .filter(|id| self.face_ids.contains(id)));
        match is_plain {
            true => Array::new(),
            false => order,
        }
    }

    fn rows(&self, ids: &Array<u32>) -> Vec<usize> {
        (0..ids.len())
            .filter(|&row| self.point_ids.contains(&ids[row]))
            .collect()
    }

    fn spherical(&self, spherical: &super::Spherical) -> super::Spherical {
        let rows = self.rows(&spherical.points);
        super::Spherical {
            points: pick(&spherical.points, &rows),
            centers: pick(&spherical.centers, &rows),
            first_radii: pick(&spherical.first_radii, &rows),
            second_radii: pick(&spherical.second_radii, &rows),
        }
    }

    fn attribute(&self, attribute: &super::Attribute) -> super::Attribute {
        use super::AttributeValues as Values;
        let indices = self.of(attribute.on);
        super::Attribute {
            values: match &attribute.values {
                Values::Bool(values) => Values::Bool(pick(values, indices)),
                Values::Integer(values) => Values::Integer(pick(values, indices)),
                Values::Float(values) => Values::Float(pick(values, indices)),
                Values::Float2(values) => Values::Float2(pick(values, indices)),
                Values::Float3(values) => Values::Float3(pick(values, indices)),
                Values::Color(values) => Values::Color(pick(values, indices)),
            },
            ..attribute.clone()
        }
    }

    fn corner_deltas<T: Element>(&self, deltas: &CornerDeltas<T>) -> CornerDeltas<T> {
        let rows: Vec<usize> = (0..deltas.corners.len())
            .filter(|&row| self.face_ids.contains(&deltas.corners[row][0]))
            .collect();
        CornerDeltas {
            corners: pick(&deltas.corners, &rows),
            values: pick(&deltas.values, &rows),
        }
    }

    fn shape(&self, shape: &MorphShape) -> MorphShape {
        let rows = self.rows(&shape.points);
        MorphShape {
            points: pick(&shape.points, &rows),
            positions: pick(&shape.positions, &rows),
            normals: self.corner_deltas(&shape.normals),
            uvs: shape
                .uvs
                .iter()
                .map(|(key, deltas)| (key.clone(), self.corner_deltas(deltas)))
                .collect(),
            colors: shape
                .colors
                .iter()
                .map(|(key, deltas)| {
                    let deltas = match deltas {
                        ColorDeltas::Points { points, values } => {
                            let rows = self.rows(points);
                            ColorDeltas::Points {
                                points: pick(points, &rows),
                                values: pick(values, &rows),
                            }
                        }
                        ColorDeltas::Corners(deltas) => {
                            ColorDeltas::Corners(self.corner_deltas(deltas))
                        }
                    };
                    (key.clone(), deltas)
                })
                .collect(),
        }
    }
}

impl Mesh {
    /// Leaves out joints without weight and morphs without effect.
    #[must_use]
    pub fn without_unused(mut self) -> Mesh {
        if let Some(weights) = &mut self.weights {
            let mut used = vec![false; weights.joints.len()];
            for &joint in weights.bones.iter() {
                used[joint as usize] = true;
            }
            if used.contains(&false) {
                weights.retain_joints(&used);
            }
        }
        self.morphs.retain(|morph| {
            std::iter::once(&morph.shape)
                .chain(morph.between.values().map(|between| &between.shape))
                .any(|shape| {
                    !shape.points.is_empty()
                        || !shape.normals.corners.is_empty()
                        || shape.uvs.values().any(|deltas| !deltas.corners.is_empty())
                        || !shape.colors.is_empty()
                })
        });
        self
    }
}
