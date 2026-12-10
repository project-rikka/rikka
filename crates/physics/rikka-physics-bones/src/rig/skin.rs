use glam::{Mat4, Vec3};
use rikka_model_core::{Model, NodeId};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RestVertex {
    pub position: Vec3,
    pub node: NodeId,
}

pub(super) fn rest_vertices(model: &Model, rest: &[Mat4]) -> Vec<RestVertex> {
    let mut vertices = Vec::new();
    for (index, node) in model.nodes.iter().enumerate() {
        let Some(mesh) = node.mesh.map(|mesh| model.mesh(mesh)) else {
            continue;
        };
        let owner = NodeId(index as u32);
        let skin = node.skin.map(|skin| model.skin(skin));
        let placed = rest.get(index).copied().unwrap_or(Mat4::IDENTITY);
        let palette: Vec<(NodeId, Mat4)> = skin.map_or_else(Vec::new, |skin| {
            skin.joints
                .iter()
                .zip(&skin.inverse_bind)
                .map(|(joint, bind)| {
                    let world = rest.get(joint.index()).copied().unwrap_or(Mat4::IDENTITY);
                    (*joint, world * *bind)
                })
                .collect()
        });
        for (vertex, position) in mesh.vertices.positions.iter().enumerate() {
            if skin.is_none() {
                vertices.push(RestVertex {
                    position: placed.transform_point3(*position),
                    node: owner,
                });
                continue;
            };
            let influences = mesh.vertices.influences(vertex);
            let mut blended = Vec3::ZERO;
            let mut total = 0.0;
            let mut strongest = (owner, 0.0);
            for (joint, weight) in influences.into_iter().flatten() {
                let Some((joint_node, skinning)) = palette.get(usize::from(joint)) else {
                    continue;
                };
                if weight <= 0.0 {
                    continue;
                }
                blended += skinning.transform_point3(*position) * weight;
                total += weight;
                if weight > strongest.1 {
                    strongest = (*joint_node, weight);
                }
            }
            if total > 0.0 {
                vertices.push(RestVertex {
                    position: blended / total,
                    node: strongest.0,
                });
            }
        }
    }
    vertices
}
