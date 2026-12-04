use rikka_model_core::glam::Mat4;

use serde_json::Value;

use crate::document::{self, Document, Interpolation as SourceDocument, Path};
use crate::read::accessor::Accessors;
use crate::write::ANIMATED_PROPERTIES;
use rikka_model_core::ImportCtx;
use rikka_model_core::ModelBuilder;
use rikka_model_core::NodeId;
use rikka_model_core::Skin;
use rikka_model_core::Warning;
use rikka_model_core::{
    Animation, Channel, Curve, Interpolation, PropertyChannel, PropertyTrack, Switches, Track,
    Weights,
};
use rikka_model_core::{Error, Result};

pub(crate) fn read_skins(
    document: &Document,
    accessors: &Accessors<'_>,
    builder: &mut ModelBuilder,
    ctx: &mut ImportCtx<'_>,
) -> Result<()> {
    for (index, described) in document.skins.iter().enumerate() {
        ctx.checkpoint()?;
        let name = described
            .name
            .clone()
            .unwrap_or_else(|| format!("skin{index}"));
        let joints = named_nodes(document, &described.joints, &name)?;
        let inverse_bind = match described.inverse_bind_matrices {
            Some(accessor) => accessors.matrices(accessor)?,
            None => vec![Mat4::IDENTITY; joints.len()],
        };
        if inverse_bind.len() < joints.len() {
            return Err(Error::Damaged(format!(
                "skin \"{name}\" binds {} joints with {} matrices",
                joints.len(),
                inverse_bind.len()
            )));
        }
        builder.add_skin(Skin {
            name,
            inverse_bind: inverse_bind[..joints.len()].to_vec(),
            joints,
            skeleton: described
                .skeleton
                .filter(|node| (*node as usize) < document.nodes.len())
                .map(NodeId),
        });
    }
    Ok(())
}

fn named_nodes(document: &Document, joints: &[u32], name: &str) -> Result<Vec<NodeId>> {
    joints
        .iter()
        .map(|joint| match (*joint as usize) < document.nodes.len() {
            true => Ok(NodeId(*joint)),
            false => Err(Error::Damaged(format!(
                "skin \"{name}\" references missing node {joint}"
            ))),
        })
        .collect()
}

pub(crate) fn read_animations(
    document: &Document,
    accessors: &Accessors<'_>,
    builder: &mut ModelBuilder,
    ctx: &mut ImportCtx<'_>,
) -> Result<()> {
    for (index, described) in document.animations.iter().enumerate() {
        ctx.checkpoint()?;
        let name = described
            .name
            .clone()
            .unwrap_or_else(|| format!("animation{index}"));
        let mut animation = Animation::new(name.clone());
        let mut properties = Vec::new();
        for (slot, channel) in described.channels.iter().enumerate() {
            let what = format!("channel {slot} of animation \"{name}\"");
            match read_channel(document, accessors, described, channel, &what, ctx)? {
                Some(Read::Pose(read)) => animation.channels.push(read),
                Some(Read::Property(node, track)) => properties.push((node, track)),
                None => {}
            }
        }
        properties.extend(animated_properties(document, described, &name, ctx));
        if animation.channels.is_empty() && properties.is_empty() {
            continue;
        }
        let id = builder.add_animation(animation);
        builder
            .model_mut()
            .property_channels
            .extend(
                properties
                    .into_iter()
                    .map(|(target, track)| PropertyChannel {
                        animation: id,
                        target,
                        track,
                    }),
            );
    }
    Ok(())
}

enum Read {
    Pose(Channel),
    Property(NodeId, PropertyTrack),
}

#[derive(Clone, Copy)]
enum Aim {
    Path(Path),
    Visibility,
    LightColor,
    LightScalar(fn(Curve<f32>) -> PropertyTrack),
}

fn aim(
    document: &Document,
    channel: &document::Channel,
    what: &str,
    ctx: &mut ImportCtx<'_>,
) -> Option<(u32, Aim)> {
    let target = &channel.target;
    if target.path != Path::Pointer {
        return Some((target.node?, Aim::Path(target.path)));
    }
    let pointer = &target.extensions.animation_pointer.as_ref()?.pointer;
    let parts: Vec<&str> = pointer.trim_start_matches('/').split('/').collect();
    let aimed = match parts.as_slice() {
        ["nodes", node, property] => {
            let path = match *property {
                "translation" => Some(Path::Translation),
                "rotation" => Some(Path::Rotation),
                "scale" => Some(Path::Scale),
                "weights" => Some(Path::Weights),
                _ => None,
            };
            node.parse().ok().zip(path.map(Aim::Path))
        }
        [
            "nodes",
            node,
            "extensions",
            "KHR_node_visibility",
            "visible",
        ] => node.parse().ok().map(|node| (node, Aim::Visibility)),
        [
            "extensions",
            "KHR_lights_punctual",
            "lights",
            light,
            property @ ..,
        ] => {
            let light: Option<u32> = light.parse().ok();
            let holder = document.nodes.iter().position(|node| {
                node.extensions
                    .lights_punctual
                    .as_ref()
                    .is_some_and(|held| Some(held.light) == light)
            });
            let aim = match property {
                ["color"] => Some(Aim::LightColor),
                ["intensity"] => Some(Aim::LightScalar(PropertyTrack::LightIntensity)),
                ["range"] => Some(Aim::LightScalar(PropertyTrack::LightRange)),
                ["spot", "innerConeAngle"] => Some(Aim::LightScalar(PropertyTrack::SpotInnerAngle)),
                ["spot", "outerConeAngle"] => Some(Aim::LightScalar(PropertyTrack::SpotOuterAngle)),
                _ => None,
            };
            holder.map(|node| node as u32).zip(aim)
        }
        _ => None,
    };
    if aimed.is_none() {
        ctx.warn(Warning::Unsupported(format!(
            "skipping {what}: unsupported animation pointer \"{pointer}\""
        )));
    }
    aimed
}

fn animated_properties(
    document: &Document,
    described: &document::Animation,
    name: &str,
    ctx: &mut ImportCtx<'_>,
) -> Vec<(NodeId, PropertyTrack)> {
    let Some(Value::Array(entries)) = described
        .extras
        .as_ref()
        .and_then(|extras| extras.get(ANIMATED_PROPERTIES))
    else {
        return Vec::new();
    };
    let read = entries
        .iter()
        .filter_map(|entry| animated_property(document, entry))
        .collect::<Vec<_>>();
    if read.len() < entries.len() {
        ctx.warn(Warning::Repaired(format!(
            "skipping {} malformed animated properties of animation \"{name}\"",
            entries.len() - read.len()
        )));
    }
    read
}

fn animated_property(document: &Document, entry: &Value) -> Option<(NodeId, PropertyTrack)> {
    let node = u32::try_from(entry.get("node")?.as_u64()?).ok()?;
    if node as usize >= document.nodes.len() {
        return None;
    }
    let name = entry.get("name")?.as_str()?.to_owned();
    let times: Vec<f32> = entry
        .get("times")?
        .as_array()?
        .iter()
        .map(|time| time.as_f64().map(|time| time as f32))
        .collect::<Option<_>>()?;
    let values = entry.get("values")?.as_array()?;
    let interpolation = match entry.get("interpolation").and_then(Value::as_str) {
        Some("STEP") => Interpolation::Step,
        Some("CUBICSPLINE") => Interpolation::CubicSpline,
        _ => Interpolation::Linear,
    };
    let track = match values.first()? {
        Value::Bool(_) => PropertyTrack::Flag {
            name,
            switches: Switches {
                values: values.iter().map(Value::as_bool).collect::<Option<_>>()?,
                times,
            },
        },
        _ => PropertyTrack::Number {
            name,
            curve: Curve {
                values: values
                    .iter()
                    .map(|value| value.as_f64().map(|value| value as f32))
                    .collect::<Option<_>>()?,
                times,
                interpolation,
            },
        },
    };
    let consistent = match &track {
        PropertyTrack::Flag { switches, .. } => switches.times.len() == switches.values.len(),
        PropertyTrack::Number { curve, .. } => {
            curve.values.len() == curve.times.len() * curve.interpolation.stride()
        }
        _ => false,
    };
    let ascending = track.times().windows(2).all(|pair| pair[0] <= pair[1]);
    (consistent && ascending).then_some((NodeId(node), track))
}

fn read_channel(
    document: &Document,
    accessors: &Accessors<'_>,
    described: &document::Animation,
    channel: &document::Channel,
    what: &str,
    ctx: &mut ImportCtx<'_>,
) -> Result<Option<Read>> {
    let Some((target, aimed)) = aim(document, channel, what, ctx) else {
        return Ok(None);
    };
    if target as usize >= document.nodes.len() {
        ctx.warn(Warning::Repaired(format!(
            "{what} targets missing node {target}"
        )));
        return Ok(None);
    }
    let Some(sampler) = described.samplers.get(channel.sampler as usize) else {
        ctx.warn(Warning::Repaired(format!(
            "{what} references missing sampler {}",
            channel.sampler
        )));
        return Ok(None);
    };

    let times = accessors.scalars(sampler.input)?;
    if times.is_empty() {
        return Ok(None);
    }
    ctx.charge_keyframes(times.len())?;
    let interpolation = match sampler.interpolation {
        SourceDocument::Linear => Interpolation::Linear,
        SourceDocument::Step => Interpolation::Step,
        SourceDocument::CubicSpline => Interpolation::CubicSpline,
    };
    let expected = times.len() * interpolation.stride();
    let values = accessors.count(sampler.output)?;

    let path = match aimed {
        Aim::Path(path) => path,
        Aim::Visibility | Aim::LightColor | Aim::LightScalar(_) if values != expected => {
            ctx.warn(Warning::Repaired(format!(
                "skipping {what}: {values} values for {expected} keyframes"
            )));
            return Ok(None);
        }
        Aim::Visibility => {
            let values = accessors.scalars(sampler.output)?;
            let switches = Switches {
                values: values.iter().map(|value| *value != 0.0).collect(),
                times,
            };
            return Ok(Some(Read::Property(
                NodeId(target),
                PropertyTrack::Visibility(switches),
            )));
        }
        Aim::LightColor => {
            let curve = Curve {
                times,
                values: accessors.vec3(sampler.output)?,
                interpolation,
            };
            return Ok(Some(Read::Property(
                NodeId(target),
                PropertyTrack::LightColor(curve),
            )));
        }
        Aim::LightScalar(track) => {
            let curve = Curve {
                times,
                values: accessors.scalars(sampler.output)?,
                interpolation,
            };
            return Ok(Some(Read::Property(NodeId(target), track(curve))));
        }
    };
    let track = match path {
        Path::Pointer => return Ok(None),
        Path::Translation | Path::Scale | Path::Rotation if values != expected => {
            ctx.warn(Warning::Repaired(format!(
                "skipping {what}: {values} values for {expected} keyframes"
            )));
            return Ok(None);
        }
        Path::Translation => Track::Translation(Curve {
            times,
            values: accessors.vec3(sampler.output)?,
            interpolation,
        }),
        Path::Scale => Track::Scale(Curve {
            times,
            values: accessors.vec3(sampler.output)?,
            interpolation,
        }),
        Path::Rotation => Track::Rotation(Curve {
            times,
            values: accessors.quats(sampler.output)?,
            interpolation,
        }),
        Path::Weights => {
            let read = accessors.scalars(sampler.output)?;
            if expected == 0 || !read.len().is_multiple_of(expected) {
                ctx.warn(Warning::Repaired(format!(
                    "skipping {what}: {} morph weights for {expected} keyframes",
                    read.len()
                )));
                return Ok(None);
            }
            Track::Weights(Weights {
                count: read.len() / expected,
                times,
                values: read,
                interpolation,
            })
        }
    };

    Ok(Some(Read::Pose(Channel {
        target: NodeId(target),
        track,
    })))
}
