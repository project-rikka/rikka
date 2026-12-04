mod rest;
mod sample;

use std::collections::{BTreeMap, BTreeSet};

use rikka_gltf::{Container, Toon};
use rikka_humanoid::Anatomy;
use rikka_model_core::glam::{Quat, Vec3};
use rikka_model_core::{
    Animation, Channel, Curve, Error, ExportCtx, HumanBone, Model, ModelBuilder, Node, NodeId,
    Requirement, Result, Stage, Track, Transform, Warning,
};

use super::encode;
use crate::ANIMATION_NAME;
use crate::animation::{AnimatedExpression, AnimatedLookAt, VrmAnimation};
use crate::document as raw;
use crate::expression::ExpressionName;

use rest::Skeleton;
use sample::{Frame, Sampler, times};

const LOOK_AT_NODE: &str = "lookAt";

const STILL: f32 = 1e-4;

pub(crate) fn write(model: &Model, ctx: &mut ExportCtx<'_>) -> Result<Vec<u8>> {
    let animation = model.animations.first().ok_or(Error::Unmet {
        format: ANIMATION_NAME,
        requirement: Requirement::Animation,
    })?;
    let anatomy = Anatomy::recognize(model);
    let missing: Vec<HumanBone> = anatomy.humanoid().missing().collect();
    if !missing.is_empty() {
        return Err(Error::Unmet {
            format: ANIMATION_NAME,
            requirement: Requirement::Humanoid { missing },
        });
    }
    let skeleton = Skeleton::t_pose(model, anatomy.humanoid(), anatomy.forward());
    let source = model.extensions.get::<VrmAnimation>();
    let expressions = written_expressions(source, ctx);
    let look_at = source.and_then(|source| source.look_at);
    report_losses(model, animation, &skeleton, &expressions, look_at, ctx);
    ctx.report(Stage::Writing, 0.1);

    let baked = Sampler::new(
        model,
        animation,
        &skeleton,
        &expressions,
        look_at.and_then(|look_at| look_at.node),
    )
    .bake();
    ctx.checkpoint()?;
    ctx.report(Stage::Writing, 0.4);

    let (written, described) = assemble(model, animation, &skeleton, &expressions, look_at, baked)?;
    let mut composition = rikka_gltf::compose(&written, ctx, Container::Binary, Toon::Kept)?;
    composition.set_extension(
        raw::VRM_ANIMATION,
        encode("a VRM animation extension", &described)?,
    );
    composition.use_extension(raw::VRM_ANIMATION);
    ctx.checkpoint()?;
    rikka_gltf::finish(composition, ctx, Container::Binary)
}

fn written_expressions(
    source: Option<&VrmAnimation>,
    ctx: &mut ExportCtx<'_>,
) -> Vec<AnimatedExpression> {
    let Some(source) = source else {
        return Vec::new();
    };
    let mut seen = BTreeSet::new();
    let mut written = Vec::with_capacity(source.expressions.len());
    for expression in &source.expressions {
        let refusal = match &expression.name {
            ExpressionName::Preset(preset) if preset.is_look_at() => {
                Some("gaze is animated through lookAt")
            }
            ExpressionName::Custom(name) if crate::ExpressionPreset::from_name(name).is_some() => {
                Some("it repeats a preset name")
            }
            name if !seen.insert(name.as_str().to_owned()) => Some("it repeats another"),
            _ => None,
        };
        match refusal {
            Some(reason) => ctx.warn(Warning::Repaired(format!(
                "dropping expression \"{}\": {reason}",
                expression.name.as_str()
            ))),
            None => written.push(expression.clone()),
        }
    }
    written
}

fn report_losses(
    model: &Model,
    animation: &Animation,
    skeleton: &Skeleton,
    expressions: &[AnimatedExpression],
    look_at: Option<AnimatedLookAt>,
    ctx: &mut ExportCtx<'_>,
) {
    if model.animations.len() > 1 {
        ctx.warn(Warning::Unsupported(format!(
            "{ANIMATION_NAME} keeps the first animation, dropping {} others",
            model.animations.len() - 1
        )));
    }
    if !model.meshes.is_empty() {
        ctx.warn(Warning::Unsupported(format!(
            "{ANIMATION_NAME} cannot store meshes, dropping them"
        )));
    }

    let mut kept = vec![false; model.nodes.len()];
    for bone in &skeleton.bones {
        let mut node = Some(bone.node);
        while let Some(at) = node.filter(|at| !kept[at.index()]) {
            kept[at.index()] = true;
            node = model.node(at).parent;
        }
    }
    let animated = expressions
        .iter()
        .map(|expression| expression.node)
        .chain(look_at.and_then(|look_at| look_at.node));
    for node in animated {
        kept[node.index()] = true;
    }
    let dropped: BTreeSet<NodeId> = animation
        .channels
        .iter()
        .filter(|channel| !kept[channel.target.index()] && !times(&channel.track).is_empty())
        .map(|channel| channel.target)
        .collect();
    if !dropped.is_empty() {
        ctx.warn(Warning::Unsupported(format!(
            "{ANIMATION_NAME} keeps only humanoid bones, expressions and gaze, dropping the motion of {} other nodes",
            dropped.len()
        )));
    }

    let moved = |track: &Track, rest: Transform| match track {
        Track::Translation(curve) => curve
            .values
            .iter()
            .any(|value| (*value - rest.translation).length() > STILL * (1.0 + value.length())),
        _ => false,
    };
    let scaled = |track: &Track| match track {
        Track::Scale(curve) => curve
            .values
            .iter()
            .any(|value| (*value - Vec3::ONE).abs().max_element() > STILL),
        _ => false,
    };
    let mut translated = BTreeSet::new();
    let mut resized = BTreeSet::new();
    for bone in &skeleton.bones {
        for channel in animation
            .channels
            .iter()
            .filter(|channel| channel.target == bone.node)
        {
            let rest = model.node(bone.node).transform;
            if bone.parent.is_some() && moved(&channel.track, rest) {
                translated.insert(bone.bone.name());
            }
            if scaled(&channel.track) {
                resized.insert(bone.bone.name());
            }
        }
    }
    if !translated.is_empty() {
        ctx.warn(Warning::Unsupported(format!(
            "{ANIMATION_NAME} moves only the hips, dropping the translation of {}",
            translated.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
    if !resized.is_empty() {
        ctx.warn(Warning::Unsupported(format!(
            "{ANIMATION_NAME} cannot scale humanoid bones, dropping the scale of {}",
            resized.into_iter().collect::<Vec<_>>().join(", ")
        )));
    }
}

fn assemble(
    model: &Model,
    animation: &Animation,
    skeleton: &Skeleton,
    expressions: &[AnimatedExpression],
    look_at: Option<AnimatedLookAt>,
    baked: Vec<(f64, Frame)>,
) -> Result<(Model, raw::VrmAnimation)> {
    let mut builder = ModelBuilder::new()
        .coordinates(model.metadata.coordinates)
        .unit_scale(model.metadata.unit_scale);
    let mut bones: Vec<NodeId> = Vec::with_capacity(skeleton.bones.len());
    for bone in &skeleton.bones {
        let mut node = Node::new(bone.bone.name())
            .transform(Transform::from_translation(bone.offset(&skeleton.bones)));
        node.parent = bone.parent.map(|parent| bones[parent]);
        bones.push(builder.add_node(node));
    }
    let faces: Vec<NodeId> = expressions
        .iter()
        .map(|expression| builder.add_node(Node::new(expression.name.as_str())))
        .collect();
    let gaze = look_at
        .and_then(|look_at| look_at.node)
        .map(|_| builder.add_node(Node::new(LOOK_AT_NODE)));

    let times: Vec<f32> = baked.iter().map(|(time, _)| *time as f32).collect();
    let mut channels = Vec::with_capacity(bones.len() + faces.len() + 2);
    for (slot, (bone, node)) in skeleton.bones.iter().zip(&bones).enumerate() {
        channels.push(rotation(
            *node,
            &times,
            baked.iter().map(|(_, frame)| frame.rotations[slot]),
        ));
        if bone.parent.is_none() {
            channels.push(Channel {
                target: *node,
                track: Track::Translation(Curve::linear(
                    times.clone(),
                    baked.iter().map(|(_, frame)| frame.hips).collect(),
                )),
            });
        }
    }
    for (slot, node) in faces.iter().enumerate() {
        channels.push(Channel {
            target: *node,
            track: Track::Translation(Curve::linear(
                times.clone(),
                baked
                    .iter()
                    .map(|(_, frame)| Vec3::new(frame.weights[slot], 0.0, 0.0))
                    .collect(),
            )),
        });
    }
    if let Some(node) = gaze {
        channels.push(rotation(
            node,
            &times,
            baked
                .iter()
                .map(|(_, frame)| frame.gaze.unwrap_or(Quat::IDENTITY)),
        ));
    }
    builder.add_animation(Animation {
        name: animation.name.clone(),
        channels,
    });

    let mut preset = BTreeMap::new();
    let mut custom = BTreeMap::new();
    for (expression, node) in expressions.iter().zip(&faces) {
        let animated = raw::AnimatedNode { node: node.0 };
        match &expression.name {
            ExpressionName::Preset(name) => preset.insert(name.name().to_owned(), animated),
            ExpressionName::Custom(name) => custom.insert(name.clone(), animated),
        };
    }
    let described = raw::VrmAnimation {
        spec_version: raw::SPEC_VERSION.to_owned(),
        humanoid: Some(raw::Humanoid {
            human_bones: skeleton
                .bones
                .iter()
                .zip(&bones)
                .map(|(bone, node)| (bone.bone.name().to_owned(), raw::HumanBone { node: node.0 }))
                .collect(),
        }),
        expressions: (!faces.is_empty()).then_some(raw::AnimatedExpressions { preset, custom }),
        look_at: look_at.map(|look_at| raw::AnimatedLookAt {
            node: gaze.map(|node| node.0),
            offset_from_head_bone: look_at.offset_from_head.map(|offset| offset.to_array()),
        }),
    };
    Ok((builder.finish()?, described))
}

fn rotation(target: NodeId, times: &[f32], values: impl Iterator<Item = Quat>) -> Channel {
    let mut previous = Quat::IDENTITY;
    let continuous = values
        .map(|value| {
            let value = match previous.dot(value) < 0.0 {
                true => -value,
                false => value,
            };
            previous = value;
            value
        })
        .collect();
    Channel {
        target,
        track: Track::Rotation(Curve::linear(times.to_vec(), continuous)),
    }
}
