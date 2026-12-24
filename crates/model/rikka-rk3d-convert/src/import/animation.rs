use glam::{Mat3, Mat4, Quat, Vec3, Vec4};
use rikka_model_core::{
    Animation as Source, Curve, Interpolation, PropertyTrack, Track, Transform, Weights,
};
use rikka_rk3d::{Animation, AnimationChannel, AnimationTarget, KeyInterpolation, KeyMaker};

use super::Reading;

fn interpolation_of(interpolation: Interpolation) -> KeyInterpolation {
    match interpolation {
        Interpolation::Step => KeyInterpolation::Step,
        Interpolation::Linear => KeyInterpolation::Linear,
        Interpolation::CubicSpline => KeyInterpolation::Cubic,
    }
}

fn values<T: Copy, const N: usize>(
    curve: &Curve<T>,
    value: impl Fn(T) -> [f32; N],
    tangent: impl Fn(T) -> [f32; N],
) -> Vec<f32> {
    let is_cubic = curve.interpolation == Interpolation::CubicSpline;
    curve
        .values
        .iter()
        .enumerate()
        .flat_map(|(at, &held)| match is_cubic && at % 3 != 1 {
            true => tangent(held),
            false => value(held),
        })
        .collect()
}

impl Reading<'_> {
    pub(super) fn read_animations(&mut self) {
        let mut keys = KeyMaker::new();
        for (index, source) in self.model.animations.iter().enumerate() {
            let mut animation = self.animation(source);
            if let Some(id) = self.model.animation_id(index) {
                for channel in self.model.property_channels_of(id) {
                    animation
                        .channels
                        .extend(self.property(channel.target, &channel.track));
                }
            }
            animation.channels.retain(|channel| {
                !channel.times.is_empty()
                    && channel.times.is_sorted_by(|one, other| one < other)
                    && channel.values.len() == channel.expected_values()
            });
            if !animation.channels.is_empty() {
                let key = keys.make(&source.name, &format!("animation-{}", index + 1));
                self.document.animations.insert(key, animation);
            }
        }
    }

    fn animation(&self, source: &Source) -> Animation {
        let mut animation = Animation {
            name: source.name.clone(),
            ..Animation::default()
        };
        for channel in &source.channels {
            if let Track::Weights(weights) = &channel.track {
                animation
                    .channels
                    .extend(self.weights(channel.target, weights));
                continue;
            }
            let Some(at) = self.bones.index(channel.target) else {
                continue;
            };
            let bone = self.bones.place(at);
            let (above, own) = self.bones.frames(at);
            animation
                .channels
                .push(moved(&channel.track, bone, above, own));
        }
        animation
    }

    fn weights(&self, node: rikka_model_core::NodeId, weights: &Weights) -> Vec<AnimationChannel> {
        (0..weights.count)
            .flat_map(|target| {
                let values: Vec<f32> = weights
                    .values
                    .iter()
                    .skip(target)
                    .step_by(weights.count.max(1))
                    .copied()
                    .collect();
                self.morph_binds(node, target as u32, 1.0)
                    .into_iter()
                    .map(move |bind| AnimationChannel {
                        target: AnimationTarget::Morph { morph: bind.morph },
                        interpolation: interpolation_of(weights.interpolation),
                        times: weights.times.clone(),
                        values: values.clone(),
                    })
            })
            .collect()
    }

    fn property(
        &self,
        node: rikka_model_core::NodeId,
        track: &PropertyTrack,
    ) -> Vec<AnimationChannel> {
        match track {
            PropertyTrack::Visibility(switches) => self
                .nodes
                .get(&node)
                .into_iter()
                .flatten()
                .map(|part| AnimationChannel {
                    target: AnimationTarget::Visibility { part: part.clone() },
                    interpolation: KeyInterpolation::Step,
                    times: switches.times.clone(),
                    values: switches
                        .values
                        .iter()
                        .map(|&shown| f32::from(shown))
                        .collect(),
                })
                .collect(),
            PropertyTrack::Number { name, curve } => vec![AnimationChannel {
                target: AnimationTarget::Number { name: name.clone() },
                interpolation: interpolation_of(curve.interpolation),
                times: curve.times.clone(),
                values: curve.values.clone(),
            }],
            _ => Vec::new(),
        }
    }
}

fn moved(track: &Track, bone: rikka_rk3d::ElementRef, above: Mat4, own: Mat4) -> AnimationChannel {
    let turn = Transform::from_matrix(above).rotation;
    let linear = Mat3::from_mat4(above);
    let shrink = Transform::from_matrix(above).scale / Transform::from_matrix(own).scale;
    let rotated = |value: Quat| Vec4::from(turn * value).to_array();
    match track {
        Track::Translation(curve) => AnimationChannel {
            target: AnimationTarget::Translation { bone },
            interpolation: interpolation_of(curve.interpolation),
            times: curve.times.clone(),
            values: values(
                curve,
                |value| above.transform_point3(value).to_array(),
                |tangent| (linear * tangent).to_array(),
            ),
        },
        Track::Rotation(curve) => AnimationChannel {
            target: AnimationTarget::Rotation { bone },
            interpolation: interpolation_of(curve.interpolation),
            times: curve.times.clone(),
            values: values(curve, rotated, rotated),
        },
        Track::Scale(curve) => AnimationChannel {
            target: AnimationTarget::Scale { bone },
            interpolation: interpolation_of(curve.interpolation),
            times: curve.times.clone(),
            values: values(
                curve,
                |value: Vec3| (value * shrink).to_array(),
                |tangent: Vec3| (tangent * shrink).to_array(),
            ),
        },
        Track::Weights(_) => unreachable!("weights are read as morphs"),
    }
}
