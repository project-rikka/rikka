use rikka_model_core::glam::{Mat4, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::document::Node;
use crate::read::geometry::{Shape, triples};
use crate::read::graph::{Graph, Object};
use rikka_model_core::ImportCtx;
use rikka_model_core::ModelBuilder;
use rikka_model_core::NodeId;
use rikka_model_core::Result;
use rikka_model_core::Warning;
use rikka_model_core::{BetweenTarget, INFLUENCES, MorphTarget, Repeats};
use rikka_model_core::{Skin, SkinId};

const DELTA_BYTES: usize = size_of::<u32>() + 2 * size_of::<Vec3>();

pub(crate) struct Bound<'a> {
    pub nodes: &'a FxHashMap<i64, NodeId>,
    pub world: &'a FxHashMap<i64, Mat4>,
    pub mesh: Mat4,
}

pub(crate) fn skin(
    geometry: &Object<'_>,
    shape: &mut Shape,
    graph: &Graph<'_>,
    bound: &Bound<'_>,
    builder: &mut ModelBuilder,
    ctx: &mut ImportCtx<'_>,
) -> Result<Option<SkinId>> {
    let Some(deformer) = graph
        .sources(geometry.id)
        .map(|(object, _)| object)
        .find(|object| object.is("Deformer", "Skin"))
    else {
        return Ok(None);
    };

    let controls = shape.control_vertices.len();
    let mut joints: Vec<NodeId> = Vec::new();
    let mut inverse_bind: Vec<Mat4> = Vec::new();
    let mut found: Vec<(u32, (u16, f32))> = Vec::new();
    let mut bound_clusters = FxHashSet::default();

    for (cluster, _) in graph.sources(deformer.id) {
        ctx.checkpoint()?;
        if !cluster.is("Deformer", "Cluster") || !bound_clusters.insert(cluster.id) {
            continue;
        }
        let Some((bone, &joint)) = graph
            .sources(cluster.id)
            .filter(|(object, _)| object.kind == "Model")
            .find_map(|(object, _)| Some((object, bound.nodes.get(&object.id)?)))
        else {
            continue;
        };

        let slot = joints.len() as u16;
        joints.push(joint);
        inverse_bind.push(bind(
            cluster,
            bound.world.get(&bone.id).copied(),
            bound.mesh,
        ));

        let indices = cluster
            .node
            .child("Indexes")
            .map(Node::ints)
            .unwrap_or_default();
        let weights = cluster
            .node
            .child("Weights")
            .map(Node::doubles)
            .unwrap_or_default();
        for (&control, &weight) in indices.iter().zip(weights.iter()) {
            let Ok(control) = usize::try_from(control) else {
                continue;
            };
            if control < controls && weight > 0.0 {
                found.push((control as u32, (slot, weight as f32)));
            }
        }
    }

    if joints.is_empty() {
        return Ok(None);
    }
    bind_vertices(shape, &found);
    Ok(Some(builder.add_skin(Skin {
        name: deformer.name.clone(),
        joints,
        inverse_bind,
        skeleton: None,
    })))
}

fn bind(cluster: &Object<'_>, bone_world: Option<Mat4>, mesh_world: Mat4) -> Mat4 {
    if let Some(matrix) = matrix(cluster.node, "Transform") {
        return matrix;
    }
    let link = matrix(cluster.node, "TransformLink").or(bone_world);
    match link {
        Some(link) => link.inverse() * mesh_world,
        None => Mat4::IDENTITY,
    }
}

fn matrix(node: &Node, name: &str) -> Option<Mat4> {
    let doubles = node.child(name)?.doubles();
    let values: [f64; 16] = doubles.get(..16)?.try_into().ok()?;
    let matrix = Mat4::from_cols_array(&values.map(|value| value as f32));
    (matrix != Mat4::ZERO).then_some(matrix)
}

fn bind_vertices(shape: &mut Shape, found: &[(u32, (u16, f32))]) {
    let controls = shape.control_vertices.len();
    let mut offsets = vec![0usize; controls + 1];
    for &(control, _) in found {
        offsets[control as usize + 1] += 1;
    }
    for control in 0..controls {
        offsets[control + 1] += offsets[control];
    }
    let mut cursor = offsets.clone();
    let mut influences = vec![(0u16, 0.0f32); found.len()];
    for &(control, influence) in found {
        let slot = &mut cursor[control as usize];
        influences[*slot] = influence;
        *slot += 1;
    }
    for control in 0..controls {
        let control_influences = &influences[offsets[control]..offsets[control + 1]];
        for &vertex in shape.control_vertices.of(control) {
            shape
                .mesh
                .vertices
                .set_influences(vertex as usize, control_influences);
        }
    }
    if let Some(detail) = &mut shape.mesh.detail {
        let widest = offsets.windows(2).map(|pair| pair[1] - pair[0]).max();
        if widest.unwrap_or(0) > INFLUENCES {
            let mut owners = vec![0usize; shape.mesh.vertices.len()];
            for control in 0..controls {
                for &vertex in shape.control_vertices.of(control) {
                    owners[vertex as usize] = control;
                }
            }
            for control in owners {
                let row = &influences[offsets[control]..offsets[control + 1]];
                detail.influences.push(row.iter().copied());
            }
        }
    }
}

pub(crate) fn morphs(
    geometry: &Object<'_>,
    shape: &mut Shape,
    graph: &Graph<'_>,
    ctx: &mut ImportCtx<'_>,
) -> Result<Vec<(i64, f32)>> {
    let mut weights = Vec::new();
    let mut read_channels = FxHashSet::default();
    for (deformer, _) in graph.sources(geometry.id) {
        if !deformer.is("Deformer", "BlendShape") {
            continue;
        }
        for (channel, _) in graph.sources(deformer.id) {
            ctx.checkpoint()?;
            if !channel.is("Deformer", "BlendShapeChannel") || !read_channels.insert(channel.id) {
                continue;
            }
            let shapes: Vec<&Object<'_>> = graph
                .sources(channel.id)
                .map(|(object, _)| object)
                .filter(|object| object.kind == "Geometry" && object.sub_kind == "Shape")
                .collect();
            let detailed = shape.mesh.detail.is_some();
            if shapes.len() > 1 && !detailed {
                ctx.warn(Warning::Unsupported(format!(
                    "blend channel \"{}\" has {} in-between shapes, reading only the last",
                    channel.name,
                    shapes.len()
                )));
            }
            let Some(last) = shapes.last() else {
                continue;
            };
            let Some(target) = target(last, &channel.name, shape) else {
                continue;
            };
            ctx.charge((target.vertices.len() * DELTA_BYTES) as u64)?;
            let place = shape.mesh.morph_targets.len() as u32;
            shape.mesh.morph_targets.push(target);
            if detailed {
                let betweens = betweens(channel, &shapes, place, shape, ctx)?;
                let detail = shape.mesh.detail.get_or_insert_default();
                detail.betweens.extend(betweens);
            }
            let percent = channel
                .props
                .number("DeformPercent")
                .or_else(|| channel.node.child_number("DeformPercent"))
                .unwrap_or(0.0);
            weights.push((channel.id, percent as f32 / 100.0));
        }
    }
    Ok(weights)
}

fn betweens(
    channel: &Object<'_>,
    shapes: &[&Object<'_>],
    target_index: u32,
    shape: &Shape,
    ctx: &mut ImportCtx<'_>,
) -> Result<Vec<BetweenTarget>> {
    let full: Vec<f64> = channel
        .node
        .child("FullWeights")
        .map(|node| node.doubles().to_vec())
        .unwrap_or_default();
    let Some(&whole) = full.get(shapes.len() - 1).filter(|whole| **whole > 0.0) else {
        return Ok(Vec::new());
    };
    let mut betweens = Vec::new();
    for (object, weight) in shapes.iter().zip(&full).take(shapes.len() - 1) {
        if let Some(found) = target(object, &object.name, shape) {
            ctx.charge((found.vertices.len() * DELTA_BYTES) as u64)?;
            betweens.push(BetweenTarget {
                target: target_index,
                weight: (weight / whole) as f32,
                shape: found,
            });
        }
    }
    Ok(betweens)
}

fn target(shape_object: &Object<'_>, name: &str, shape: &Shape) -> Option<MorphTarget> {
    let node = shape_object.node;
    let indices = node.child("Indexes")?.ints();
    let positions = triples(node.child("Vertices")?);
    let normals = node.child("Normals").map(triples).unwrap_or_default();

    let mut target = MorphTarget::new(name);
    for (slot, &control) in indices.iter().enumerate() {
        let Ok(control) = usize::try_from(control) else {
            continue;
        };
        let vertices = shape.control_vertices.of(control);
        let Some(&position) = positions.get(slot) else {
            continue;
        };
        for &vertex in vertices {
            target.push(vertex, position, normals.get(slot).copied());
        }
    }
    target.merge(Repeats::KeepFirst);
    (!target.vertices.is_empty()).then_some(target)
}
