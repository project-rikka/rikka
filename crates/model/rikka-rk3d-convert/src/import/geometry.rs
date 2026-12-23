use glam::{Mat3, Mat4, Vec2, Vec3, Vec4};
use rikka_model_core::{Mesh as ModelMesh, Model, NodeId, SkinId};
use rikka_polymesh::{FromMesh, Polymesh};
use rikka_rk3d::{
    Attribute, AttributeValues, CornerDeltas, CornerId, ElementKind, InBetween, Key, KeyMaker,
    Lineage, Mesh, MorphShape, PartRef, Skinning, Spherical,
};
use rustc_hash::FxHashMap;

use super::rig::Bones;
use crate::export::MORE_UVS;
use crate::skinning::{blended, normal_matrix};

#[derive(Clone, Debug)]
pub(super) struct MorphPlace {
    pub(super) part: PartRef,
    pub(super) morph: Key,
}

pub(super) struct Whole {
    pub(super) mesh: Mesh,
    pub(super) morphs: Vec<Key>,
}

pub(super) struct Placing<'a> {
    pub(super) model: &'a Model,
    pub(super) bones: &'a Bones,
    pub(super) world: &'a [Mat4],
}

impl Placing<'_> {
    pub(super) fn read(&self, node: NodeId, lineage: Lineage) -> Option<Whole> {
        let held = self.model.node(node);
        let mut mesh = self.model.mesh(held.mesh?).clone();
        if mesh.indices.is_empty() {
            return None;
        }
        self.place(&mut mesh, node, held.skin);
        let names: Vec<String> = mesh
            .morph_targets
            .iter()
            .map(|target| target.name.clone())
            .collect();
        for (index, target) in mesh.morph_targets.iter_mut().enumerate() {
            target.name = format!("m{index}");
        }
        let joints: Vec<String> = held
            .skin
            .map(|skin| {
                let joints = &self.model.skin(skin).joints;
                joints
                    .iter()
                    .map(|joint| match self.bones.index(*joint) {
                        Some(at) => self.bones.body_name(at),
                        None => String::new(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let uv_name = mesh
            .detail
            .as_ref()
            .map(|detail| detail.uv_name.clone())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "UVMap".to_owned());
        let options = FromMesh::new().joint_names(joints).uv_map(uv_name);
        let polymesh = Polymesh::from_mesh(&mesh, &options);
        let mut result = Mesh::from_polymesh(&polymesh, lineage);
        let corners = Corners::new(&mesh, &result);
        self.name_morphs(&mut result, &names);
        corners.betweens(&mesh, &mut result);
        if !result.normals.is_empty() {
            corners.normals(&mesh, &mut result);
        }
        self.read_pmx(&corners, &mut result);
        Some(Whole {
            morphs: result
                .morphs
                .iter()
                .map(|morph| morph.key.clone())
                .collect(),
            mesh: result,
        })
    }

    fn name_morphs(&self, mesh: &mut Mesh, names: &[String]) {
        let mut keys = KeyMaker::new();
        for (index, (morph, name)) in mesh.morphs.iter_mut().zip(names).enumerate() {
            morph.key = keys.make(name, &format!("morph-{}", index + 1));
            morph.name.clone_from(name);
        }
    }

    fn place(&self, mesh: &mut ModelMesh, node: NodeId, skin: Option<SkinId>) {
        let hanging = self.bones.hanging(self.model, node, self.world);
        let count = mesh.vertices.len();
        let matrices: Vec<Mat4> = match skin.filter(|_| mesh.vertices.is_skinned()) {
            None => vec![hanging; count],
            Some(skin) => {
                let joints = self.bones.skin(skin);
                let first = joints.first().copied().unwrap_or(hanging);
                match joints.iter().all(|joint| *joint == first) {
                    true => vec![first; count],
                    false => (0..count)
                        .map(|vertex| {
                            let influences = mesh.vertices.influences(vertex);
                            let row = influences
                                .into_iter()
                                .flatten()
                                .filter(|(_, weight)| *weight > 0.0)
                                .filter_map(|(joint, weight)| {
                                    Some((*joints.get(joint as usize)?, weight))
                                });
                            blended(row, first)
                        })
                        .collect(),
                }
            }
        };
        if matrices.iter().all(|matrix| *matrix == Mat4::IDENTITY) {
            return;
        }
        let turns: Vec<Mat3> = matrices.iter().copied().map(normal_matrix).collect();
        for (position, matrix) in mesh.vertices.positions.iter_mut().zip(&matrices) {
            *position = matrix.transform_point3(*position);
        }
        for (normal, turn) in mesh.vertices.normals.iter_mut().zip(&turns) {
            *normal = (*turn * *normal).normalize_or(Vec3::Y);
        }
        let betweens = mesh
            .detail
            .iter_mut()
            .flat_map(|detail| &mut detail.betweens);
        for target in mesh
            .morph_targets
            .iter_mut()
            .chain(betweens.map(|between| &mut between.shape))
        {
            for (at, &vertex) in target.vertices.iter().enumerate() {
                let vertex = vertex as usize;
                target.positions[at] = matrices[vertex].transform_vector3(target.positions[at]);
                if let Some(normal) = target.normals.get_mut(at) {
                    *normal = turns[vertex] * *normal;
                }
            }
        }
        if matrices[0].determinant() < 0.0 {
            mesh.flip_winding();
        }
    }

    fn read_pmx(&self, corners: &Corners, mesh: &mut Mesh) {
        let Some(pmx) = self.model.extensions.get::<rikka_mmd::Pmx>() else {
            return;
        };
        let held = &pmx.vertices;
        if held.weights.len() != corners.vertex_count {
            return;
        }
        let points = mesh.point_count();
        let of_point = |point: usize| corners.point_vertices[point] as usize;
        let codes: Vec<u8> = (0..points)
            .map(|point| match held.weights[of_point(point)] {
                rikka_mmd::PmxWeight::Quaternion => Skinning::DualQuaternion as u8,
                rikka_mmd::PmxWeight::Spherical => Skinning::Spherical as u8,
                _ => Skinning::Linear as u8,
            })
            .collect();
        let spherical: FxHashMap<u32, &rikka_mmd::PmxSpherical> = held
            .spherical
            .iter()
            .map(|spherical| (spherical.vertex, spherical))
            .collect();
        let source = self.model.mesh(pmx.mesh);
        let mut codes = codes;
        let mut rows = Vec::new();
        for (point, code) in codes.iter_mut().enumerate() {
            if *code != Skinning::Spherical as u8 {
                continue;
            }
            let vertex = of_point(point);
            let influences = source.vertices.influences(vertex).unwrap_or_default();
            match spherical.get(&(vertex as u32)) {
                Some(found) if influences[1].1 > 0.0 => {
                    let is_turned = influences[0].0 > influences[1].0;
                    let (first, second) = match is_turned {
                        true => (found.radius1, found.radius0),
                        false => (found.radius0, found.radius1),
                    };
                    rows.push((mesh.points[point], found.centre, first, second));
                }
                _ => *code = Skinning::Linear as u8,
            }
        }
        if codes.iter().any(|&code| code != 0) {
            mesh.skinning = codes.into();
            mesh.spherical = Spherical {
                points: rows.iter().map(|row| row.0).collect(),
                centers: rows.iter().map(|row| row.1).collect(),
                first_radii: rows.iter().map(|row| row.2).collect(),
                second_radii: rows.iter().map(|row| row.3).collect(),
            };
        }
        if held.edge_scales.len() == corners.vertex_count
            && held.edge_scales.iter().any(|&scale| scale != 1.0)
        {
            let scales: Vec<f32> = (0..points)
                .map(|point| held.edge_scales[of_point(point)])
                .collect();
            if scales.iter().any(|&scale| scale != 1.0) {
                mesh.outline_scale = scales.into();
            }
        }
        for (name, uvs) in MORE_UVS.iter().zip(&held.additional_uvs) {
            if uvs.iter().all(|uv| *uv == Vec4::ZERO) {
                continue;
            }
            let values: Vec<Vec4> = (0..points).map(|point| uvs[of_point(point)]).collect();
            let attribute = Attribute {
                name: (*name).to_owned(),
                on: ElementKind::Point,
                values: AttributeValues::Color(values.into()),
            };
            mesh.attributes
                .insert(Key::new(name).expect("the name is a key"), attribute);
        }
        corners.uv_morphs(pmx, mesh);
    }
}

struct Corners {
    vertex_count: usize,
    vertices: Vec<u32>,
    ids: Vec<CornerId>,
    point_vertices: Vec<u32>,
}

impl Corners {
    fn new(source: &ModelMesh, mesh: &Mesh) -> Corners {
        let vertices: Vec<u32> = match &source.polygons {
            Some(polygons) => polygons.corner_vertices.clone(),
            None => source.indices.clone(),
        };
        let mut point_vertices = vec![0; mesh.point_count()];
        for (&point, &vertex) in mesh.corners.iter().zip(&vertices).rev() {
            point_vertices[point as usize] = vertex;
        }
        Corners {
            vertex_count: source.vertices.len(),
            ids: mesh.corner_ids(),
            vertices,
            point_vertices,
        }
    }

    fn deltas<T: rikka_rk3d::Element>(&self, moved: &FxHashMap<u32, T>) -> CornerDeltas<T> {
        let mut found: Vec<(CornerId, T)> = self
            .vertices
            .iter()
            .zip(&self.ids)
            .filter_map(|(vertex, id)| Some((*id, *moved.get(vertex)?)))
            .collect();
        found.sort_unstable_by_key(|(id, _)| *id);
        CornerDeltas {
            corners: found.iter().map(|(id, _)| *id).collect(),
            values: found.iter().map(|(_, value)| *value).collect(),
        }
    }

    fn normals(&self, source: &ModelMesh, mesh: &mut Mesh) {
        for (morph, target) in mesh.morphs.iter_mut().zip(&source.morph_targets) {
            let moved: FxHashMap<u32, Vec3> = target
                .vertices
                .iter()
                .copied()
                .zip(target.normals.iter().copied())
                .filter(|(_, normal)| normal.length_squared() > 1e-10)
                .collect();
            if !moved.is_empty() {
                morph.shape.normals = self.deltas(&moved);
            }
        }
    }

    fn betweens(&self, source: &ModelMesh, mesh: &mut Mesh) {
        let Some(detail) = &source.detail else {
            return;
        };
        for between in &detail.betweens {
            let moved: FxHashMap<u32, Vec3> = between
                .shape
                .vertices
                .iter()
                .copied()
                .zip(between.shape.positions.iter().copied())
                .collect();
            let rows: Vec<(u32, Vec3)> = mesh
                .points
                .iter()
                .zip(&self.point_vertices)
                .filter_map(|(id, vertex)| Some((*id, *moved.get(vertex)?)))
                .filter(|(_, delta)| *delta != Vec3::ZERO)
                .collect();
            let Some(morph) = mesh.morphs.get_mut(between.target as usize) else {
                continue;
            };
            let mut keys = KeyMaker::with_taken(morph.between.keys());
            let percent = (between.weight * 100.0).round();
            let key = keys.make(&format!("at-{percent}"), "between");
            let shape = MorphShape {
                points: rows.iter().map(|(id, _)| *id).collect(),
                positions: rows.iter().map(|(_, delta)| *delta).collect(),
                ..MorphShape::default()
            };
            if between.weight > 0.0 && between.weight < 1.0 {
                let weight = between.weight;
                morph.between.insert(key, InBetween { weight, shape });
            }
        }
    }

    fn uv_morphs(&self, pmx: &rikka_mmd::Pmx, mesh: &mut Mesh) {
        let Some(map) = mesh.uv_maps.first().map(|map| map.key.clone()) else {
            return;
        };
        for (morph, source) in mesh.morphs.iter_mut().zip(&pmx.morphs) {
            let rikka_mmd::PmxOffsets::Uv {
                channel: 0,
                offsets,
            } = &source.offsets
            else {
                continue;
            };
            let moved: FxHashMap<u32, Vec2> = offsets
                .iter()
                .map(|offset| (offset.vertex, Vec2::new(offset.offset.x, -offset.offset.y)))
                .collect();
            let deltas = self.deltas(&moved);
            if !deltas.corners.is_empty() {
                morph.shape.uvs.insert(map.clone(), deltas);
            }
        }
    }
}
