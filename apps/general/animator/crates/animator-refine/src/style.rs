use std::f32::consts::TAU;

use animator_body::{Body, EYES, HumanPose, MUSCLE_COUNT, muscles};
use rikka_model_core::glam::{Quat, Vec3};

use crate::PARALLEL;
use crate::score::roots_of;
use crate::series::{Value, box_mean};

const SLOW_FRAMES: f32 = 24.0;
const FAST_FRAMES: f32 = 2.0;
const PASSES: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Shaping {
    size: f32,
    snap: f32,
}

impl Shaping {
    fn shaped(self, raw: f32, fast: f32, slow: f32) -> f32 {
        slow + self.size * ((fast - slow) + self.snap * (raw - fast))
    }

    fn series(self, raw: &[f32]) -> Vec<f32> {
        let (slow, fast) = (smooth(raw, SLOW_FRAMES), smooth(raw, FAST_FRAMES));
        raw.iter()
            .zip(fast)
            .zip(slow)
            .map(|((raw, fast), slow)| self.shaped(*raw, fast, slow))
            .collect()
    }
}

pub(crate) fn style(body: &Body, poses: &mut [HumanPose], size: f32, snap: f32) {
    if size == 1.0 && snap == 1.0 {
        return;
    }
    let shaping = Shaping { size, snap };
    let before = poses.to_vec();
    let shaped = PARALLEL.map(0..MUSCLE_COUNT, |muscle| {
        (!EYES.contains(&muscle)).then(|| {
            let own = &muscles()[muscle];
            let raw: Vec<f32> = before
                .iter()
                .map(|pose| own.angle(pose.muscles[muscle]))
                .collect();
            shaping
                .series(&unwound(raw))
                .into_iter()
                .map(|angle| own.value(angle))
                .collect::<Vec<f32>>()
        })
    });
    let roots = Vec3::filtered(&roots_of(&before), |raw| shaping.series(raw));
    let turns = turned(shaping, &before);
    for (at, pose) in poses.iter_mut().enumerate() {
        for (value, series) in pose.muscles.iter_mut().zip(&shaped) {
            if let Some(series) = series {
                *value = series[at];
            }
        }
        pose.root_pos = roots[at];
        pose.root_rot = turns[at];
        body.clamp_around(pose, &before[at], true);
    }
}

fn unwound(mut angles: Vec<f32>) -> Vec<f32> {
    for at in 1..angles.len() {
        let turns = ((angles[at] - angles[at - 1]) / TAU).round();
        angles[at] -= turns * TAU;
    }
    angles
}

fn turned(shaping: Shaping, poses: &[HumanPose]) -> Vec<Quat> {
    let turns: Vec<Quat> = poses.iter().map(|pose| pose.root_rot).collect();
    let slow = Quat::filtered(&turns, |raw| smooth(raw, SLOW_FRAMES));
    let offsets: Vec<Vec3> = slow
        .iter()
        .zip(&turns)
        .map(|(slow, turn)| slow.offset_to(*turn))
        .collect();
    let fast = Vec3::filtered(&offsets, |raw| smooth(raw, FAST_FRAMES));
    slow.iter()
        .zip(offsets.iter().zip(&fast))
        .map(|(slow, (offset, fast))| {
            slow.moved((*fast + shaping.snap * (*offset - *fast)) * shaping.size)
        })
        .collect()
}

fn smooth(values: &[f32], sigma: f32) -> Vec<f32> {
    let width = (12.0 * sigma * sigma / PASSES as f32 + 1.0).sqrt();
    let radius = ((width - 1.0) * 0.5).round() as usize;
    (0..PASSES).fold(values.to_vec(), |values, _| box_mean(&values, radius))
}
