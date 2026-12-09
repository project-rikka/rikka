use crate::FigureSource;
use animator_body::{Expression, HumanBone};
use rikka_model::glam::{EulerRot, Quat, Vec3};
use rikka_model::vrm::{AnimatedExpression, AnimatedLookAt, ExpressionName, Vrm, VrmAnimation};
use rikka_model::{Node, NodeId, Transform};

use crate::channels::{is_silent, transform_channels};
use crate::error::{Error, Result};
use crate::figure::{Baked, clip, skeleton_of};
use crate::format::{MotionFormat, Reason};
use crate::performance::Performance;

const LOOK_AT: &str = "lookAt";

pub(crate) fn figure(figure: &FigureSource, performance: &Performance) -> Result<Baked> {
    let body = figure.body.as_ref().ok_or(Error::Unsupported {
        format: MotionFormat::Vrma.name(),
        reason: Reason::NeedsHumanoid,
    })?;
    let humanoid = figure.anatomy.humanoid().clone();
    let eyes: Vec<NodeId> = [HumanBone::LeftEye, HumanBone::RightEye]
        .into_iter()
        .filter_map(|bone| humanoid.bone(bone))
        .collect();
    let mut model = skeleton_of(&figure.model);
    let mut animation = clip(&figure.name, &figure.model, performance, &eyes);

    let mut expressions = Vec::new();
    for (name, weights) in expression_weights(figure, performance) {
        if is_silent(&weights) {
            continue;
        }
        let node = add_root(&mut model, format!("expression:{}", name.as_str()));
        let samples: Vec<Transform> = weights
            .iter()
            .map(|weight| Transform {
                translation: Vec3::new(weight[0], 0.0, 0.0),
                ..Transform::IDENTITY
            })
            .collect();
        animation
            .channels
            .extend(transform_channels(node, &samples, Transform::IDENTITY));
        expressions.push(AnimatedExpression { name, node });
    }

    let gazes: Vec<Transform> = performance
        .humans
        .iter()
        .map(|human| {
            let pose = human.as_ref().unwrap_or(body.rest_pose());
            let left = body.local_rotation(HumanBone::LeftEye, pose);
            let right = body.local_rotation(HumanBone::RightEye, pose);
            let (yaw, pitch, _) = left.slerp(right, 0.5).to_euler(EulerRot::YXZ);
            Transform {
                rotation: Quat::from_euler(EulerRot::YXZ, yaw, pitch, 0.0),
                ..Transform::IDENTITY
            }
        })
        .collect();
    let gaze = transform_channels(NodeId(0), &gazes, Transform::IDENTITY);
    let look_at = (!gaze.is_empty()).then(|| {
        let node = add_root(&mut model, LOOK_AT.to_owned());
        animation
            .channels
            .extend(gaze.into_iter().map(|channel| rikka_model::Channel {
                target: node,
                ..channel
            }));
        AnimatedLookAt {
            node: Some(node),
            offset_from_head: None,
        }
    });

    model.extensions.insert(VrmAnimation {
        humanoid,
        expressions,
        look_at,
    });
    model.animations.push(animation);
    Ok(Baked {
        model,
        warnings: Vec::new(),
    })
}

fn expression_weights(
    figure: &FigureSource,
    performance: &Performance,
) -> Vec<(ExpressionName, Vec<Vec<f32>>)> {
    let faces = &figure.faces;
    match figure.model.extensions.contains::<Vrm>() {
        true => faces
            .morphs()
            .iter()
            .enumerate()
            .map(|(index, morph)| {
                let weights = performance
                    .amounts
                    .iter()
                    .map(|amounts| vec![amounts.amount(index)])
                    .collect();
                (ExpressionName::from(morph.name()), weights)
            })
            .collect(),
        false => Expression::ALL
            .into_iter()
            .filter(|expression| faces.has(*expression))
            .map(|expression| {
                let weights = performance
                    .amounts
                    .iter()
                    .map(|amounts| vec![faces.strength_in(amounts, expression)])
                    .collect();
                (ExpressionName::from(expression.name()), weights)
            })
            .collect(),
    }
}

fn add_root(model: &mut rikka_model::Model, name: String) -> NodeId {
    let node = NodeId(model.nodes.len() as u32);
    model.nodes.push(Node::new(name));
    model.roots.push(node);
    node
}
