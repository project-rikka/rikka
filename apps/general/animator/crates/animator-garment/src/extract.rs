use std::collections::BTreeMap;

use animator_wardrobe::Wardrobe;
use rikka_humanoid::Anatomy;
use rikka_model_core::glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use rikka_model_core::{
    Bounds, Material, MaterialId, Mesh, MeshId, Model, Node, NodeId, Submesh, Vertices,
};

use crate::error::{Error, Result};

pub(crate) const NODE: &str = "Garment";

#[derive(Debug)]
pub struct Extraction {
    pub model: Model,
    pub frame: Mat4,
    pub bone: Option<NodeId>,
}

pub fn extract_named(figure: &Model, materials: &[String]) -> Result<Extraction> {
    let wardrobe = Wardrobe::from_model(figure);
    let ids: Vec<MaterialId> = wardrobe
        .materials(materials.iter().map(String::as_str))
        .collect();
    extract(figure, &ids)
}

pub fn extract(figure: &Model, materials: &[MaterialId]) -> Result<Extraction> {
    let rest = figure.world_transforms();
    let mut vertices = Vertices::default();
    let mut indices: Vec<u32> = Vec::new();
    let mut submeshes: Vec<Submesh> = Vec::new();
    let mut weights: BTreeMap<NodeId, f32> = BTreeMap::new();
    let mut carried = Carried::default();
    for (index, node) in figure.nodes.iter().enumerate() {
        let Some(mesh_id) = node.mesh else {
            continue;
        };
        let mesh = figure.mesh(mesh_id);
        let taken: Vec<&Submesh> = mesh
            .submeshes
            .iter()
            .filter(|submesh| {
                submesh.index_count > 0
                    && submesh
                        .material
                        .is_some_and(|material| materials.contains(&material))
            })
            .collect();
        if taken.is_empty() {
            continue;
        }
        let skin = node
            .skin
            .filter(|_| mesh.vertices.is_skinned())
            .map(|skin| figure.skin(skin));
        let palette: Vec<Mat4> = skin.map_or_else(Vec::new, |skin| {
            skin.joints
                .iter()
                .zip(&skin.inverse_bind)
                .map(|(joint, bind)| rest[joint.index()] * *bind)
                .collect()
        });
        let placement = rest[index];
        let mut mapped = vec![u32::MAX; mesh.vertices.len()];
        carried.note(&mesh.vertices);
        for submesh in taken {
            let first = indices.len() as u32;
            let from = submesh.first_index as usize;
            let to = (from + submesh.index_count as usize).min(mesh.indices.len());
            for &source in &mesh.indices[from..to] {
                let slot = &mut mapped[source as usize];
                if *slot == u32::MAX {
                    *slot = vertices.positions.len() as u32;
                    let matrix = match skin {
                        Some(skin) => blended(
                            mesh,
                            source as usize,
                            skin.joints.as_slice(),
                            &palette,
                            &mut weights,
                        ),
                        None => placement,
                    };
                    push_vertex(&mut vertices, mesh, source as usize, matrix);
                }
                indices.push(*slot);
            }
            submeshes.push(Submesh {
                name: submesh.name.clone(),
                first_index: first,
                index_count: indices.len() as u32 - first,
                material: submesh.material,
                bounds: Bounds::default(),
            });
        }
    }
    if indices.is_empty() {
        return Err(Error::Empty);
    }
    carried.keep(&mut vertices);
    let forward = Anatomy::recognize(figure).forward();
    let facing = Vec3::new(forward.x, 0.0, forward.z).normalize_or(Vec3::Z);
    let turn = Quat::from_rotation_y(facing.x.atan2(facing.z));
    let unturn = turn.inverse();
    let turned = Bounds::from_points(vertices.positions.iter().map(|position| unturn * *position));
    let origin = Vec3::new(turned.center().x, turned.min.y, turned.center().z);
    let frame = Mat4::from_quat(turn) * Mat4::from_translation(origin);
    let local = frame.inverse();
    let rotate = Mat3::from_quat(unturn);
    for position in &mut vertices.positions {
        *position = local.transform_point3(*position);
    }
    for normal in &mut vertices.normals {
        *normal = (rotate * *normal).normalize_or_zero();
    }
    for tangent in &mut vertices.tangents {
        *tangent = (rotate * tangent.truncate())
            .normalize_or_zero()
            .extend(tangent.w);
    }
    let mut mesh = Mesh {
        vertices,
        indices,
        submeshes,
        ..Mesh::new(NODE)
    };
    mesh.finalize();
    let used: Vec<bool> = (0..figure.materials.len())
        .map(|index| materials.contains(&MaterialId(index as u32)))
        .collect();
    let model = Model {
        nodes: vec![Node::new(NODE).mesh(MeshId(0))],
        roots: vec![NodeId(0)],
        meshes: vec![mesh],
        materials: figure
            .materials
            .iter()
            .zip(&used)
            .map(|(material, used)| match used {
                true => material.clone(),
                false => Material::new(material.name.clone()),
            })
            .collect(),
        textures: figure.textures.clone(),
        images: figure.images.clone(),
        metadata: figure.metadata.clone(),
        ..Model::default()
    };
    model.validate()?;
    let bone = weights
        .into_iter()
        .fold(
            None,
            |best: Option<(NodeId, f32)>, (node, weight)| match best {
                Some((_, most)) if most >= weight => best,
                _ => Some((node, weight)),
            },
        )
        .map(|(node, _)| node);
    Ok(Extraction { model, frame, bone })
}

fn blended(
    mesh: &Mesh,
    vertex: usize,
    joints: &[NodeId],
    palette: &[Mat4],
    weights: &mut BTreeMap<NodeId, f32>,
) -> Mat4 {
    let slots = mesh.vertices.joints[vertex];
    let shares = mesh.vertices.weights[vertex].to_array();
    let mut matrix = Mat4::ZERO;
    let mut total = 0.0;
    for (slot, share) in slots.iter().zip(shares) {
        let (Some(joint), Some(bind)) = (
            joints.get(usize::from(*slot)),
            palette.get(usize::from(*slot)),
        ) else {
            continue;
        };
        if share <= 0.0 {
            continue;
        }
        matrix += *bind * share;
        total += share;
        *weights.entry(*joint).or_default() += share;
    }
    match total > 0.0 {
        true => matrix * (1.0 / total),
        false => Mat4::IDENTITY,
    }
}

const WHITE: [u8; 4] = [u8::MAX; 4];
const FLAT_TANGENT: Vec4 = Vec4::new(1.0, 0.0, 0.0, 1.0);

#[derive(Default)]
struct Carried {
    normals: bool,
    tangents: bool,
    uvs: bool,
    second_uvs: bool,
    colors: bool,
}

impl Carried {
    fn note(&mut self, vertices: &Vertices) {
        self.normals |= !vertices.normals.is_empty();
        self.tangents |= !vertices.tangents.is_empty();
        self.uvs |= !vertices.uvs.is_empty();
        self.second_uvs |= !vertices.second_uvs.is_empty();
        self.colors |= !vertices.colors.is_empty();
    }

    fn keep(&self, vertices: &mut Vertices) {
        if !self.normals {
            vertices.normals.clear();
        }
        if !self.tangents {
            vertices.tangents.clear();
        }
        if !self.uvs {
            vertices.uvs.clear();
        }
        if !self.second_uvs {
            vertices.second_uvs.clear();
        }
        if !self.colors {
            vertices.colors.clear();
        }
    }
}

fn push_vertex(vertices: &mut Vertices, mesh: &Mesh, vertex: usize, matrix: Mat4) {
    let source = &mesh.vertices;
    let linear = Mat3::from_mat4(matrix);
    vertices
        .positions
        .push(matrix.transform_point3(source.positions[vertex]));
    vertices.normals.push(
        source
            .normals
            .get(vertex)
            .map_or(Vec3::Y, |normal| (linear * *normal).normalize_or_zero()),
    );
    vertices
        .tangents
        .push(source.tangents.get(vertex).map_or(FLAT_TANGENT, |tangent| {
            (linear * tangent.truncate())
                .normalize_or_zero()
                .extend(tangent.w)
        }));
    vertices
        .uvs
        .push(source.uvs.get(vertex).copied().unwrap_or_default());
    vertices
        .second_uvs
        .push(source.second_uvs.get(vertex).copied().unwrap_or_default());
    vertices
        .colors
        .push(source.colors.get(vertex).copied().unwrap_or(WHITE));
}
