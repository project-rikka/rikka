use rikka_model_core::{Animation, Track};

use super::skeleton::{Layout, Skeleton};

pub(super) const FALLBACK_STEP: f64 = 1.0 / 30.0;

const SHORTEST_STEP: f64 = 1e-3;

const RATE_TOLERANCE: f64 = 1e-4;

const GRID_TOLERANCE: f64 = 1e-2;

#[derive(Clone, Copy, Debug)]
pub(super) struct Timing {
    pub step: f64,
    pub frames: u64,
}

impl Timing {
    pub(super) fn of(animation: Option<&Animation>, skeleton: &Skeleton) -> Self {
        let written: Vec<_> = skeleton
            .joints
            .iter()
            .filter(|joint| joint.layout != Layout::EndSite)
            .map(|joint| joint.node)
            .collect();
        let mut times: Vec<f64> = animation
            .iter()
            .flat_map(|animation| &animation.channels)
            .filter(|channel| written.contains(&channel.target))
            .flat_map(|channel| match &channel.track {
                Track::Translation(curve) | Track::Scale(curve) => curve.times.as_slice(),
                Track::Rotation(curve) => curve.times.as_slice(),
                Track::Weights(_) => &[],
            })
            .map(|&time| f64::from(time))
            .collect();
        times.sort_by(f64::total_cmp);
        times.dedup();
        let duration = times.last().copied().unwrap_or(0.0).max(0.0);
        let step = regular_step(&times).unwrap_or(FALLBACK_STEP);
        let frames = ((duration / step) - GRID_TOLERANCE).ceil().max(0.0) as u64 + 1;
        Self { step, frames }
    }
}

fn regular_step(times: &[f64]) -> Option<f64> {
    let gap = times
        .windows(2)
        .map(|pair| pair[1] - pair[0])
        .fold(f64::INFINITY, f64::min);
    if !gap.is_finite() || gap < SHORTEST_STEP {
        return None;
    }
    let rate = 1.0 / gap;
    let step = match (rate - rate.round()).abs() < RATE_TOLERANCE * rate {
        true => 1.0 / rate.round(),
        false => gap,
    };
    times
        .iter()
        .all(|time| {
            let frame = time / step;
            (frame - frame.round()).abs() < GRID_TOLERANCE
        })
        .then_some(step)
}
