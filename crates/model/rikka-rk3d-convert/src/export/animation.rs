use std::collections::BTreeMap;

use glam::{Quat, Vec3, Vec4};
use rikka_model_core::{
    Animation, Channel, Curve, Interpolation, NodeId, PropertyChannel, PropertyTrack, Switches,
    Track, Weights,
};
use rikka_rk3d::{
    Animation as Source, AnimationChannel, AnimationTarget, ElementRef, KeyInterpolation, Owner,
    PartRef, Scope,
};

use super::Scene;

fn interpolation_of(interpolation: KeyInterpolation) -> Interpolation {
    match interpolation {
        KeyInterpolation::Step => Interpolation::Step,
        KeyInterpolation::Linear => Interpolation::Linear,
        KeyInterpolation::Cubic => Interpolation::CubicSpline,
    }
}

fn curve<T>(channel: &AnimationChannel, value: impl Fn(&[f32]) -> T) -> Curve<T> {
    Curve {
        times: channel.times.clone(),
        values: channel
            .values
            .chunks_exact(channel.target.width())
            .map(value)
            .collect(),
        interpolation: interpolation_of(channel.interpolation),
    }
}

fn vector(value: &[f32]) -> Vec3 {
    Vec3::from_slice(value)
}

impl Scene<'_> {
    pub(super) fn add_animations(&mut self) {
        for source in self.document.animations.values() {
            let animation = self.animation(source);
            let id = self.builder.add_animation(animation);
            for (target, track) in self.properties(source) {
                self.builder
                    .model_mut()
                    .property_channels
                    .push(PropertyChannel {
                        animation: id,
                        target,
                        track,
                    });
            }
        }
    }

    fn animation(&mut self, source: &Source) -> Animation {
        let home = Scope::Owner(Owner::Body);
        let mut animation = Animation {
            name: source.name.clone(),
            ..Animation::default()
        };
        let mut morphs: BTreeMap<PartRef, Vec<(u32, &AnimationChannel)>> = BTreeMap::new();
        for channel in &source.channels {
            let bone = |bone: &ElementRef| self.rig.index(&bone.resolved(&home));
            let moved = match &channel.target {
                AnimationTarget::Translation { bone: target } => bone(target).map(|index| {
                    let turn = self.rig.parent_axes(index);
                    let track = curve(channel, |value| turn * vector(value));
                    (index, Track::Translation(track))
                }),
                AnimationTarget::Rotation { bone: target } => bone(target).map(|index| {
                    let above = self.rig.parent_axes(index);
                    let back = self.rig.axes(index).inverse();
                    let track = curve(channel, |value| {
                        above * Quat::from_vec4(Vec4::from_slice(value)) * back
                    });
                    (index, Track::Rotation(track))
                }),
                AnimationTarget::Scale { bone: target } => {
                    bone(target).map(|index| (index, Track::Scale(curve(channel, vector))))
                }
                AnimationTarget::Morph { morph } => {
                    let morph = morph.resolved(&home);
                    if let Scope::Part(part) = &morph.scope
                        && let Some(shown) = self.shown.get(part)
                        && let Some(&index) = shown.morphs.get(&morph.key)
                    {
                        morphs
                            .entry(part.clone())
                            .or_default()
                            .push((index, channel));
                    }
                    None
                }
                AnimationTarget::Expression { .. } => {
                    self.lose(format!(
                        "animation \"{}\" plays expressions, which models cannot hold",
                        source.name
                    ));
                    None
                }
                AnimationTarget::Visibility { .. } | AnimationTarget::Number { .. } => None,
            };
            if let Some((index, track)) = moved {
                animation.channels.push(Channel {
                    target: self.bones[index],
                    track,
                });
            }
        }
        for (part, channels) in morphs {
            let shown = &self.shown[&part];
            let base = &self.builder.model().node(shown.node).morph_weights;
            animation.channels.push(Channel {
                target: shown.node,
                track: Track::Weights(blended(base, &channels)),
            });
        }
        animation
    }

    fn properties(&self, source: &Source) -> Vec<(NodeId, PropertyTrack)> {
        source
            .channels
            .iter()
            .filter_map(|channel| match &channel.target {
                AnimationTarget::Visibility { part } => {
                    let switches = Switches {
                        times: channel.times.clone(),
                        values: channel.values.iter().map(|&value| value > 0.5).collect(),
                    };
                    Some((
                        self.shown.get(part)?.node,
                        PropertyTrack::Visibility(switches),
                    ))
                }
                AnimationTarget::Number { name } => Some((
                    self.root,
                    PropertyTrack::Number {
                        name: name.clone(),
                        curve: curve(channel, |value| value[0]),
                    },
                )),
                _ => None,
            })
            .collect()
    }
}

fn blended(base: &[f32], channels: &[(u32, &AnimationChannel)]) -> Weights {
    let mut times: Vec<f32> = channels
        .iter()
        .flat_map(|(_, channel)| channel.times.iter().copied())
        .collect();
    times.sort_by(f32::total_cmp);
    times.dedup();
    let curves: Vec<(u32, Curve<f32>)> = channels
        .iter()
        .map(|(index, channel)| (*index, curve(channel, |value| value[0])))
        .collect();
    let is_stepped = curves
        .iter()
        .all(|(_, curve)| curve.interpolation == Interpolation::Step);
    let mut values = Vec::with_capacity(times.len() * base.len());
    for &time in &times {
        let start = values.len();
        values.extend_from_slice(base);
        for (index, curve) in &curves {
            if let Some(value) = curve.sample(time) {
                values[start + *index as usize] = value;
            }
        }
    }
    Weights {
        times,
        values,
        count: base.len(),
        interpolation: match is_stepped {
            true => Interpolation::Step,
            false => Interpolation::Linear,
        },
    }
}
