use rikka_model::{Animation, Extensions, Model, NodeId, Warning};

use crate::channels::{is_silent, transform_channels, weight_channel};
use crate::performance::Performance;

#[derive(Debug)]
pub struct Baked {
    pub model: Model,
    pub warnings: Vec<Warning>,
}

pub(crate) fn skeleton_of(model: &Model) -> Model {
    let mut skeleton = Model {
        nodes: model.nodes.clone(),
        roots: model.roots.clone(),
        metadata: model.metadata.clone(),
        extensions: Extensions::default(),
        ..Model::default()
    };
    for node in &mut skeleton.nodes {
        node.mesh = None;
        node.skin = None;
        node.camera = None;
        node.light = None;
        node.morph_weights.clear();
    }
    skeleton
}

pub(crate) fn clip(
    name: &str,
    model: &Model,
    performance: &Performance,
    skipped: &[NodeId],
) -> Animation {
    let mut animation = Animation::new(name);
    for (index, node) in model.nodes.iter().enumerate() {
        let target = NodeId(index as u32);
        if skipped.contains(&target) {
            continue;
        }
        let samples = Performance::column(&performance.finals, index);
        animation
            .channels
            .extend(transform_channels(target, &samples, node.transform));
    }
    animation
}

pub(crate) fn posed(name: &str, source: &Model, performance: &Performance, meshes: bool) -> Baked {
    let mut warnings = Vec::new();
    let mut model = match meshes {
        true => {
            let mut whole = source.clone();
            whole.animations.clear();
            whole.property_channels.clear();
            whole
        }
        false => skeleton_of(source),
    };
    let mut animation = clip(name, source, performance, &[]);
    let weights = performance
        .morph_nodes
        .iter()
        .enumerate()
        .map(|(at, node)| (*node, Performance::column(&performance.weights, at)));
    for (node, samples) in weights {
        match meshes {
            true => animation.channels.extend(weight_channel(node, &samples)),
            false if !is_silent(&samples) => {
                warnings.push(Warning::Unsupported(
                    "morph motion needs the meshes: include the meshes to keep it".to_owned(),
                ));
                break;
            }
            false => {}
        }
    }
    model.animations.push(animation);
    Baked { model, warnings }
}
