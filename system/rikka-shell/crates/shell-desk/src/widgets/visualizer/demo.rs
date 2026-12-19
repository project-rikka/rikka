use std::f32::consts::TAU;

const FLOOR: f32 = 0.16;
const HUMPS: [(f32, f32, f32); 3] = [(0.12, 0.1, 0.64), (0.45, 0.18, 0.38), (0.78, 0.12, 0.22)];
const RIPPLE: f32 = 0.06;
const RIPPLE_TURNS: f32 = 6.0;
const WAVES: [(f32, f32, f32); 2] = [(2.0, 0.62, 0.0), (7.0, 0.18, 0.5)];

fn shape(along: f32) -> f32 {
    let humps: f32 = HUMPS
        .iter()
        .map(|(center, spread, height)| height * (-((along - center) / spread).powi(2)).exp())
        .sum();
    (FLOOR + humps + RIPPLE * (TAU * RIPPLE_TURNS * along).sin()).clamp(0.0, 1.0)
}

pub(super) fn spectrum(count: usize, stereo: bool, into: &mut Vec<f32>) {
    into.clear();
    match stereo {
        false => {
            let last = count.saturating_sub(1).max(1) as f32;
            into.extend((0..count).map(|index| shape(index as f32 / last)));
        }
        true => {
            let half = count / 2;
            let last = half.saturating_sub(1).max(1) as f32;
            into.extend((0..half).rev().map(|index| shape(index as f32 / last)));
            into.extend((0..count - half).map(|index| shape(index as f32 / last)));
        }
    }
}

pub(super) fn trace(shift: f32, into: &mut [f32]) {
    let last = into.len().saturating_sub(1).max(1) as f32;
    for (index, point) in into.iter_mut().enumerate() {
        let along = index as f32 / last;
        *point = WAVES
            .iter()
            .map(|(turns, height, phase)| height * (TAU * (turns * along + phase + shift)).sin())
            .sum();
    }
}
