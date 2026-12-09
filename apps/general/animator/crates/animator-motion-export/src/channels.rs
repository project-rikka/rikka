use rikka_model::bake::{self, Sample, Subdivision, TransformParts, TransformSamples};
use rikka_model::glam::Vec3;
use rikka_model::mmd::FRAMES_PER_SECOND;
use rikka_model::{
    AnimationId, Channel, Curve, Interpolation, Model, NodeId, Property, PropertyChannel,
    PropertyTrack, Switches, Track, Transform, Weights,
};

pub(crate) const ANIMATION: AnimationId = AnimationId(0);
const SEED_STRIDE: usize = 4;
const STILL_SCALE: f32 = 1e-4;
const SILENT_WEIGHT: f32 = 1e-4;

pub(crate) fn time_of(frame: u32) -> f32 {
    frame as f32 / FRAMES_PER_SECOND
}

pub(crate) fn reduced<V: Sample>(samples: &[V]) -> Vec<(u32, V)> {
    let Some(last) = samples.len().checked_sub(1) else {
        return Vec::new();
    };
    let seeds = (0..=last)
        .step_by(SEED_STRIDE)
        .chain([last])
        .map(|frame| frame as f64)
        .collect();
    bake::adaptive(seeds, Subdivision::Grid { step: 1.0 }, |at| {
        samples[at as usize].clone()
    })
    .into_iter()
    .map(|(at, value)| (at as u32, value))
    .collect()
}

pub(crate) fn moves(samples: &[Transform], rest: Transform) -> bool {
    samples
        .iter()
        .any(|sample| sample.strays(&rest, &rest, 0.0))
}

pub(crate) fn transform_channels(
    target: NodeId,
    samples: &[Transform],
    rest: Transform,
) -> Vec<Channel> {
    if !moves(samples, rest) {
        return Vec::new();
    }
    let scaled = samples
        .iter()
        .any(|sample| (sample.scale - rest.scale).abs().max_element() > STILL_SCALE);
    let reduced = reduced(samples);
    let mut baked = TransformSamples::with_capacity(reduced.len());
    for (frame, transform) in reduced {
        baked.push(time_of(frame), transform);
    }
    baked.channels(
        target,
        TransformParts {
            scale: scaled,
            ..TransformParts::PLACEMENT
        },
    )
}

pub(crate) fn changes<T: PartialEq>(samples: &[T]) -> bool {
    samples.windows(2).any(|pair| pair[0] != pair[1])
}

fn varies(samples: &[f32]) -> bool {
    samples
        .windows(2)
        .any(|pair| (pair[0] - pair[1]).abs() > STILL_SCALE)
}

fn number_curve(samples: &[f32]) -> Curve<f32> {
    let rows: Vec<Vec<f32>> = samples.iter().map(|value| vec![*value]).collect();
    let reduced = reduced(&rows);
    Curve::linear(
        reduced.iter().map(|(frame, _)| time_of(*frame)).collect(),
        reduced.into_iter().map(|(_, row)| row[0]).collect(),
    )
}

fn color_curve(samples: &[Vec3]) -> Curve<Vec3> {
    let rows: Vec<Vec<f32>> = samples
        .iter()
        .map(|value| value.to_array().to_vec())
        .collect();
    let reduced = reduced(&rows);
    Curve::linear(
        reduced.iter().map(|(frame, _)| time_of(*frame)).collect(),
        reduced
            .into_iter()
            .map(|(_, row)| Vec3::new(row[0], row[1], row[2]))
            .collect(),
    )
}

pub(crate) fn switches(samples: &[bool]) -> Switches {
    let mut switches = Switches::default();
    for (frame, value) in samples.iter().enumerate() {
        if switches.values.last() != Some(value) {
            switches.times.push(time_of(frame as u32));
            switches.values.push(*value);
        }
    }
    switches
}

pub(crate) fn visibility_channel(target: NodeId, visible: &[bool]) -> Option<PropertyChannel> {
    changes(visible).then(|| PropertyChannel {
        animation: ANIMATION,
        target,
        track: PropertyTrack::Visibility(switches(visible)),
    })
}

pub(crate) fn number_channel(
    target: NodeId,
    samples: &[f32],
    track: impl FnOnce(Curve<f32>) -> PropertyTrack,
) -> Option<PropertyChannel> {
    varies(samples).then(|| PropertyChannel {
        animation: ANIMATION,
        target,
        track: track(number_curve(samples)),
    })
}

pub(crate) fn color_channel(target: NodeId, samples: &[Vec3]) -> Option<PropertyChannel> {
    let varying = samples
        .windows(2)
        .any(|pair| (pair[0] - pair[1]).abs().max_element() > STILL_SCALE);
    varying.then(|| PropertyChannel {
        animation: ANIMATION,
        target,
        track: PropertyTrack::LightColor(color_curve(samples)),
    })
}

pub(crate) fn number_properties<'a>(
    model: &mut Model,
    target: NodeId,
    settings: impl IntoIterator<Item = (&'a str, Vec<f32>)>,
) {
    for (name, samples) in settings {
        model.nodes[target.index()]
            .properties
            .push(Property::new(name, samples[0]));
        model
            .property_channels
            .extend(number_channel(target, &samples, |curve| {
                PropertyTrack::Number {
                    name: name.to_owned(),
                    curve,
                }
            }));
    }
}

pub(crate) fn is_silent(samples: &[Vec<f32>]) -> bool {
    samples
        .iter()
        .flatten()
        .all(|weight| weight.abs() <= SILENT_WEIGHT)
}

pub(crate) fn weight_channel(target: NodeId, samples: &[Vec<f32>]) -> Option<Channel> {
    let count = samples.first()?.len();
    if count == 0 || is_silent(samples) {
        return None;
    }
    let reduced = reduced(samples);
    Some(Channel {
        target,
        track: Track::Weights(Weights {
            times: reduced.iter().map(|(frame, _)| time_of(*frame)).collect(),
            values: reduced.into_iter().flat_map(|(_, row)| row).collect(),
            count,
            interpolation: Interpolation::Linear,
        }),
    })
}
