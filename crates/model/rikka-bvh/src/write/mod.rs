mod skeleton;
mod timing;

use std::fmt::Write as _;

use rikka_model_core::glam::Vec3;
use rikka_model_core::{
    Conversion, Error, EulerOrder, ExportCtx, Limit, Model, Pose, Result, Stage, Track, Warning,
};

use crate::channel::{Axis, Channel};
use crate::{BVH_COORDINATES, BVH_UNIT_SCALE, NAME};

use skeleton::{Joint, Layout, Skeleton};
use timing::Timing;

const ROTATION_ORDER: EulerOrder = EulerOrder::Yxz;

const ROTATIONS: [Channel; 3] = [
    Channel::Rotation(Axis::Z),
    Channel::Rotation(Axis::X),
    Channel::Rotation(Axis::Y),
];

const POSITIONS: [Channel; 3] = [
    Channel::Position(Axis::X),
    Channel::Position(Axis::Y),
    Channel::Position(Axis::Z),
];

const FULL_TURN: f32 = 360.0;

const UNIT_SCALE: f32 = 1e-5;

const FRAMES_PER_CHECKPOINT: u64 = 1024;

pub(crate) fn write(model: &Model, ctx: &mut ExportCtx<'_>) -> Result<Vec<u8>> {
    let animation = model.animations.first();
    let skeleton = Skeleton::select(model, animation)?;
    report_losses(model, &skeleton, ctx);
    let timing = Timing::of(animation, &skeleton);
    let tracks = skeleton
        .joints
        .iter()
        .map(|joint| match joint.layout {
            Layout::EndSite => 0,
            Layout::Rotation => 1,
            Layout::Placement => 2,
        })
        .sum::<u64>();
    ctx.options()
        .limits
        .check(Limit::Keyframes, timing.frames.saturating_mul(tracks))?;

    let conversion = Conversion::new(
        model.metadata.coordinates,
        BVH_COORDINATES,
        model.metadata.unit_scale / BVH_UNIT_SCALE,
    );
    let mut text = String::new();
    let sequence = hierarchy(&mut text, model, &skeleton, &conversion);
    ctx.report(Stage::Writing, 0.2);
    motion(
        &mut text,
        model,
        &skeleton,
        &sequence,
        &conversion,
        timing,
        ctx,
    )?;
    Ok(text.into_bytes())
}

fn report_losses(model: &Model, skeleton: &Skeleton, ctx: &mut ExportCtx<'_>) {
    if model.animations.len() > 1 {
        ctx.warn(Warning::Unsupported(format!(
            "{NAME} keeps the first animation, dropping {} others",
            model.animations.len() - 1
        )));
    }
    if !model.meshes.is_empty() {
        ctx.warn(Warning::Unsupported(format!(
            "{NAME} cannot store meshes, dropping them"
        )));
    }
    let channels = || {
        model
            .animations
            .first()
            .into_iter()
            .flat_map(|animation| &animation.channels)
    };
    let shaped = model
        .meshes
        .iter()
        .any(|mesh| !mesh.morph_targets.is_empty());
    if !shaped && channels().any(|channel| matches!(channel.track, Track::Weights(_))) {
        ctx.warn(Warning::Unsupported(format!(
            "{NAME} cannot store morph weights, dropping them"
        )));
    }
    let unscaled = |scale: Vec3| (scale - Vec3::ONE).abs().max_element() <= UNIT_SCALE;
    let scaled = skeleton
        .joints
        .iter()
        .filter(|joint| {
            !unscaled(model.node(joint.node).transform.scale)
                || channels().any(|channel| {
                    channel.target == joint.node
                        && matches!(&channel.track, Track::Scale(curve)
                            if !curve.values.iter().all(|scale| unscaled(*scale)))
                })
        })
        .count();
    if scaled > 0 {
        ctx.warn(Warning::Unsupported(format!(
            "{NAME} cannot store scale, dropping it from {scaled} joints"
        )));
    }
}

enum Visit {
    Open { slot: usize, depth: usize },
    Close { depth: usize },
}

fn hierarchy(
    text: &mut String,
    model: &Model,
    skeleton: &Skeleton,
    conversion: &Conversion,
) -> Vec<usize> {
    text.push_str("HIERARCHY\n");
    let mut sequence = Vec::with_capacity(skeleton.joints.len());
    let mut stack: Vec<Visit> = skeleton
        .roots
        .iter()
        .rev()
        .map(|&slot| Visit::Open { slot, depth: 0 })
        .collect();
    while let Some(visit) = stack.pop() {
        match visit {
            Visit::Close { depth } => line(text, depth, "}"),
            Visit::Open { slot, depth } => {
                let joint = &skeleton.joints[slot];
                let offset = conversion.point(model.node(joint.node).transform.translation);
                if joint.layout == Layout::EndSite {
                    line(text, depth, "End Site");
                    line(text, depth, "{");
                    line(text, depth + 1, &format!("OFFSET {}", numbers(offset)));
                    line(text, depth, "}");
                    continue;
                }
                sequence.push(slot);
                let keyword = match depth {
                    0 => "ROOT",
                    _ => "JOINT",
                };
                line(text, depth, &format!("{keyword} {}", joint.name));
                line(text, depth, "{");
                line(text, depth + 1, &format!("OFFSET {}", numbers(offset)));
                line(text, depth + 1, &channels(joint));
                stack.push(Visit::Close { depth });
                stack.extend(joint.children.iter().rev().map(|&child| Visit::Open {
                    slot: child,
                    depth: depth + 1,
                }));
            }
        }
    }
    sequence
}

fn channels(joint: &Joint) -> String {
    let written: Vec<Channel> = match joint.layout {
        Layout::Placement => POSITIONS.iter().chain(&ROTATIONS).copied().collect(),
        _ => ROTATIONS.to_vec(),
    };
    let names: Vec<String> = written.iter().map(|channel| channel.name()).collect();
    format!("CHANNELS {} {}", written.len(), names.join(" "))
}

fn motion(
    text: &mut String,
    model: &Model,
    skeleton: &Skeleton,
    sequence: &[usize],
    conversion: &Conversion,
    timing: Timing,
    ctx: &mut ExportCtx<'_>,
) -> Result<()> {
    let _ = writeln!(
        text,
        "MOTION\nFrames: {}\nFrame Time: {}",
        timing.frames, timing.step
    );
    let animation = model.animations.first();
    let mut pose = Pose::rest(model);
    let mut previous: Vec<Option<Vec3>> = vec![None; sequence.len()];
    for frame in 0..timing.frames {
        if frame % FRAMES_PER_CHECKPOINT == 0 {
            ctx.checkpoint()?;
            ctx.report(
                Stage::Writing,
                0.2 + 0.8 * frame as f32 / timing.frames as f32,
            );
        }
        pose.reset(model);
        if let Some(animation) = animation {
            animation.apply((frame as f64 * timing.step) as f32, &mut pose);
        }
        let mut values: Vec<f32> = Vec::with_capacity(sequence.len() * 6);
        for (place, &slot) in sequence.iter().enumerate() {
            let joint = &skeleton.joints[slot];
            let local = conversion.transform(pose.local(joint.node));
            let angles = unwrapped(
                ROTATION_ORDER.angles(local.rotation).map(f32::to_degrees),
                previous[place],
            );
            if !(local.translation.is_finite() && angles.is_finite()) {
                return Err(Error::Invalid(format!(
                    "node \"{}\" has a transform that is not finite",
                    model.node(joint.node).name
                )));
            }
            previous[place] = Some(angles);
            if joint.layout == Layout::Placement {
                values.extend(local.translation.to_array());
            }
            values.extend([angles.z, angles.x, angles.y]);
        }
        let written: Vec<String> = values.iter().map(f32::to_string).collect();
        text.push_str(&written.join(" "));
        text.push('\n');
    }
    Ok(())
}

fn unwrapped(angles: Vec3, previous: Option<Vec3>) -> Vec3 {
    let Some(previous) = previous else {
        return angles;
    };
    let turns = ((previous - angles) / FULL_TURN).round();
    angles + turns * FULL_TURN
}

fn numbers(value: Vec3) -> String {
    format!("{} {} {}", value.x, value.y, value.z)
}

fn line(text: &mut String, depth: usize, content: &str) {
    for _ in 0..depth {
        text.push('\t');
    }
    text.push_str(content);
    text.push('\n');
}
