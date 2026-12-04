mod hierarchy;
mod motion;
mod tokens;

use rikka_model_core::bake::{TransformParts, TransformSamples};
use rikka_model_core::glam::Quat;
use rikka_model_core::{
    Animation, Confidence, ImportCtx, Input, Model, ModelBuilder, Node, NodeId, Result, Stage,
    Transform,
};

use crate::channel::{self, Channel};
use crate::{BVH_COORDINATES, BVH_UNIT_SCALE, NAME};

use hierarchy::Hierarchy;
use motion::Motion;
use tokens::Tokens;

const MAGIC: &[u8] = b"HIERARCHY";

pub(crate) fn sniff(head: &[u8]) -> Confidence {
    let text = head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head);
    let text = text.trim_ascii_start();
    let opens = text
        .get(..MAGIC.len())
        .is_some_and(|word| word.eq_ignore_ascii_case(MAGIC));
    match opens {
        true => Confidence::Yes,
        false => Confidence::No,
    }
}

pub(crate) fn read(input: &Input<'_>, ctx: &mut ImportCtx<'_>) -> Result<Model> {
    let mut tokens = Tokens::new(input.bytes());
    let hierarchy = hierarchy::parse(&mut tokens, ctx)?;
    ctx.report(Stage::Parsing, 0.2);
    let tracks = hierarchy
        .joints
        .iter()
        .map(|joint| {
            usize::from(joint.channels.iter().any(|channel| channel.is_position()))
                + usize::from(joint.channels.iter().any(|channel| channel.is_rotation()))
        })
        .sum();
    let motion = match hierarchy.motion {
        true => Some(motion::parse(
            &mut tokens,
            hierarchy.channel_count(),
            tracks,
            ctx,
        )?),
        false => None,
    };
    ctx.report(Stage::Parsing, 0.8);
    let name = input
        .path()
        .and_then(|path| path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    build(&hierarchy, motion.as_ref(), name)
}

fn build(hierarchy: &Hierarchy, motion: Option<&Motion>, name: String) -> Result<Model> {
    let mut builder = ModelBuilder::new()
        .importer(NAME)
        .coordinates(BVH_COORDINATES)
        .unit_scale(BVH_UNIT_SCALE);
    let mut nodes: Vec<NodeId> = Vec::with_capacity(hierarchy.joints.len());
    for joint in &hierarchy.joints {
        let mut node =
            Node::new(joint.name.clone()).transform(Transform::from_translation(joint.offset));
        node.parent = joint.parent.map(|parent| nodes[parent]);
        nodes.push(builder.add_node(node));
    }
    if let Some(motion) = motion.filter(|motion| motion.frames > 0) {
        builder.add_animation(animation(hierarchy, motion, &nodes, name));
    }
    builder.finish()
}

fn animation(hierarchy: &Hierarchy, motion: &Motion, nodes: &[NodeId], name: String) -> Animation {
    let stride = hierarchy.channel_count();
    let mut animation = Animation::new(name);
    let mut first = 0;
    for (joint, node) in hierarchy.joints.iter().zip(nodes) {
        let channels = &joint.channels;
        let parts = TransformParts {
            translation: channels.iter().any(|channel| channel.is_position()),
            rotation: channels.iter().any(|channel| channel.is_rotation()),
            scale: false,
        };
        if channels.is_empty() {
            continue;
        }
        let mut samples = TransformSamples::with_capacity(motion.frames);
        for frame in 0..motion.frames {
            let values = &motion.values[frame * stride + first..][..channels.len()];
            let mut transform = Transform::from_translation(joint.offset);
            let mut rotation = Quat::IDENTITY;
            for (channel, &value) in channels.iter().zip(values) {
                match *channel {
                    Channel::Position(axis) => transform.translation[axis.index()] = value,
                    Channel::Rotation(axis) => rotation *= channel::turn(axis, value),
                }
            }
            transform.rotation = rotation.normalize();
            samples.push((frame as f64 * motion.frame_time) as f32, transform);
        }
        animation.channels.extend(samples.channels(*node, parts));
        first += channels.len();
    }
    animation
}
