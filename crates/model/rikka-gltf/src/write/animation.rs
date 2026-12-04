use serde_json::{Map, Value};

use crate::document::{
    Animation as DescribedAnimation, AnimationPointer, AnimationSampler, Channel, ChannelTarget,
    ChannelTargetExtensions, Document, Index, Interpolation as DescribedInterpolation, Path, Shape,
    Skin as DescribedSkin,
};
use crate::write::buffer::{Buffered, flatten};
use crate::write::property::{
    ANIMATED_PROPERTIES, POINTER, animated_flag, animated_number, light_pointer, visibility_pointer,
};
use rikka_model_core::{AnimationId, Interpolation, Model, PropertyTrack, Track};

pub(crate) fn write(
    model: &Model,
    document: &mut Document,
    buffered: &mut Buffered,
) -> Vec<Option<Index>> {
    let mut skins = Vec::with_capacity(model.skins.len());
    for skin in &model.skins {
        if skin.joints.is_empty() {
            skins.push(None);
            continue;
        }
        document.skins.push(DescribedSkin {
            joints: skin.joints.iter().map(|joint| joint.0).collect(),
            inverse_bind_matrices: (!skin.inverse_bind.is_empty())
                .then(|| buffered.matrices(&skin.inverse_bind)),
            skeleton: skin.skeleton.map(|node| node.0),
            name: Some(skin.name.clone()).filter(|name| !name.is_empty()),
        });
        skins.push(Some((document.skins.len() - 1) as Index));
    }

    document.animations = model
        .animations
        .iter()
        .enumerate()
        .map(|(index, animation)| {
            let mut described = DescribedAnimation {
                channels: Vec::with_capacity(animation.channels.len()),
                samplers: Vec::with_capacity(animation.channels.len()),
                name: Some(animation.name.clone()).filter(|name| !name.is_empty()),
                extras: None,
            };
            for channel in &animation.channels {
                let Some((sampler, path)) = written_track(&channel.track, buffered) else {
                    continue;
                };
                described.channels.push(Channel {
                    sampler: described.samplers.len() as Index,
                    target: ChannelTarget {
                        node: Some(channel.target.0),
                        path,
                        extensions: ChannelTargetExtensions::default(),
                    },
                });
                described.samplers.push(sampler);
            }
            let id = AnimationId(index as u32);
            write_properties(model, id, &mut described, buffered);
            if described.channels.is_empty() && described.extras.is_some() {
                hold_root(model, id, &mut described, buffered);
            }
            described
        })
        .filter(|described| !described.channels.is_empty())
        .collect();
    let pointed = document.animations.iter().any(|animation| {
        animation
            .channels
            .iter()
            .any(|channel| channel.target.path == Path::Pointer)
    });
    if pointed {
        document.extensions_used.push(POINTER.to_owned());
    }
    skins
}

fn write_properties(
    model: &Model,
    animation: AnimationId,
    described: &mut DescribedAnimation,
    buffered: &mut Buffered,
) {
    let mut animated: Vec<Value> = Vec::new();
    for channel in model.property_channels_of(animation) {
        let light = model.node(channel.target).light.map(|light| light.0);
        let pointed = match &channel.track {
            PropertyTrack::Visibility(switches) if !switches.times.is_empty() => Some((
                AnimationSampler {
                    input: buffered.times(&switches.times),
                    output: buffered.flags(&switches.values),
                    interpolation: DescribedInterpolation::Step,
                },
                visibility_pointer(channel.target),
            )),
            PropertyTrack::LightColor(curve) if !curve.times.is_empty() => light.map(|light| {
                (
                    AnimationSampler {
                        input: buffered.times(&curve.times),
                        output: buffered.plain(&flatten(&curve.values), Shape::Vec3),
                        interpolation: interpolation(curve.interpolation),
                    },
                    light_pointer(light, "color"),
                )
            }),
            PropertyTrack::LightIntensity(curve)
            | PropertyTrack::LightRange(curve)
            | PropertyTrack::SpotInnerAngle(curve)
            | PropertyTrack::SpotOuterAngle(curve)
                if !curve.times.is_empty() =>
            {
                light
                    .zip(light_property(&channel.track))
                    .map(|(light, property)| {
                        (
                            AnimationSampler {
                                input: buffered.times(&curve.times),
                                output: buffered.plain(&curve.values, Shape::Scalar),
                                interpolation: interpolation(curve.interpolation),
                            },
                            light_pointer(light, property),
                        )
                    })
            }
            PropertyTrack::Number { name, curve } => {
                animated.push(animated_number(channel.target, name, curve));
                None
            }
            PropertyTrack::Flag { name, switches } => {
                animated.push(animated_flag(channel.target, name, switches));
                None
            }
            _ => None,
        };
        if let Some((sampler, pointer)) = pointed {
            described.channels.push(Channel {
                sampler: described.samplers.len() as Index,
                target: ChannelTarget {
                    node: None,
                    path: Path::Pointer,
                    extensions: ChannelTargetExtensions {
                        animation_pointer: Some(AnimationPointer { pointer }),
                        ..ChannelTargetExtensions::default()
                    },
                },
            });
            described.samplers.push(sampler);
        }
    }
    if !animated.is_empty() {
        let mut extras = Map::new();
        extras.insert(ANIMATED_PROPERTIES.to_owned(), Value::Array(animated));
        described.extras = Some(Value::Object(extras));
    }
}

fn light_property(track: &PropertyTrack) -> Option<&'static str> {
    match track {
        PropertyTrack::LightIntensity(_) => Some("intensity"),
        PropertyTrack::LightRange(_) => Some("range"),
        PropertyTrack::SpotInnerAngle(_) => Some("spot/innerConeAngle"),
        PropertyTrack::SpotOuterAngle(_) => Some("spot/outerConeAngle"),
        _ => None,
    }
}

fn hold_root(
    model: &Model,
    animation: AnimationId,
    described: &mut DescribedAnimation,
    buffered: &mut Buffered,
) {
    let Some(root) = model.roots.first() else {
        return;
    };
    let rest = model.node(*root).transform.translation;
    let end = model.animation_duration(animation);
    described.channels.push(Channel {
        sampler: described.samplers.len() as Index,
        target: ChannelTarget {
            node: Some(root.0),
            path: Path::Translation,
            extensions: ChannelTargetExtensions::default(),
        },
    });
    described.samplers.push(AnimationSampler {
        input: buffered.times(&[0.0, end]),
        output: buffered.plain(&flatten(&[rest, rest]), Shape::Vec3),
        interpolation: DescribedInterpolation::Step,
    });
}

fn interpolation(interpolation: Interpolation) -> DescribedInterpolation {
    match interpolation {
        Interpolation::Linear => DescribedInterpolation::Linear,
        Interpolation::Step => DescribedInterpolation::Step,
        Interpolation::CubicSpline => DescribedInterpolation::CubicSpline,
    }
}

fn written_track(track: &Track, buffered: &mut Buffered) -> Option<(AnimationSampler, Path)> {
    let mut sampler =
        |input: &[f32], output: Vec<f32>, shape: Shape, interpolation: Interpolation| {
            AnimationSampler {
                input: buffered.times(input),
                output: buffered.plain(&output, shape),
                interpolation: self::interpolation(interpolation),
            }
        };
    match track {
        Track::Translation(curve) if !curve.times.is_empty() => Some((
            sampler(
                &curve.times,
                flatten(&curve.values),
                Shape::Vec3,
                curve.interpolation,
            ),
            Path::Translation,
        )),
        Track::Scale(curve) if !curve.times.is_empty() => Some((
            sampler(
                &curve.times,
                flatten(&curve.values),
                Shape::Vec3,
                curve.interpolation,
            ),
            Path::Scale,
        )),
        Track::Rotation(curve) if !curve.times.is_empty() => Some((
            sampler(
                &curve.times,
                curve
                    .values
                    .iter()
                    .flat_map(rikka_model_core::glam::Quat::to_array)
                    .collect(),
                Shape::Vec4,
                curve.interpolation,
            ),
            Path::Rotation,
        )),
        Track::Weights(weights) if !weights.times.is_empty() && !weights.values.is_empty() => {
            Some((
                sampler(
                    &weights.times,
                    weights.values.clone(),
                    Shape::Scalar,
                    weights.interpolation,
                ),
                Path::Weights,
            ))
        }
        _ => None,
    }
}
