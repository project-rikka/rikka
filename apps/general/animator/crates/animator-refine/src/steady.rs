use animator_body::{Body, HumanBone, HumanPose};

use crate::PARALLEL;
use crate::score::{reworked, roots_of, turns_of};
use crate::series::{Spline, Value};

const VOLUNTARY_HERTZ: f32 = 6.0;
const NOISE_WINDOW: usize = 12;
const NOISE_CUT: f32 = 3.0;
const POP_TURN: f32 = 0.2;
const POP_TRAVEL: f32 = 0.04;
const POP_RATIO: f32 = 3.0;
const LONGEST_POP: usize = 2;

pub(crate) fn steady(body: &Body, poses: &mut [HumanPose], strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let spline = Spline::low_pass(poses.len(), VOLUNTARY_HERTZ);
    let bones: Vec<HumanBone> = HumanBone::ALL
        .iter()
        .copied()
        .filter(|bone| body.has(*bone))
        .collect();
    let roots = cleaned(&spline, roots_of(poses), POP_TRAVEL, strength);
    reworked(body, poses, &bones, |_, _, turns| {
        Some(cleaned(&spline, turns, POP_TURN, strength))
    });
    for (pose, root) in poses.iter_mut().zip(roots) {
        pose.root_pos = root;
    }
}

fn cleaned<T: Value>(spline: &Spline, mut series: Vec<T>, pop: f32, strength: f32) -> Vec<T> {
    unpop(&mut series, pop);
    let smooth = T::smoothed(spline, &series);
    let residue: Vec<_> = smooth
        .iter()
        .zip(&series)
        .map(|(smooth, value)| smooth.offset_to(*value))
        .collect();
    let sizes: Vec<f32> = residue.iter().map(|offset| offset.length()).collect();
    smooth
        .iter()
        .zip(&residue)
        .zip(noise(&sizes))
        .map(|((smooth, offset), noise)| {
            let size = offset.length();
            let kept = match size > f32::EPSILON {
                true => (1.0 - NOISE_CUT * strength * noise / size).max(0.0),
                false => 0.0,
            };
            smooth.moved(*offset * (1.0 - strength + strength * kept))
        })
        .collect()
}

pub(crate) fn noise(sizes: &[f32]) -> Vec<f32> {
    let mut window: Vec<f32> = Vec::with_capacity(2 * NOISE_WINDOW + 1);
    (0..sizes.len())
        .map(|at| {
            let span = at.saturating_sub(NOISE_WINDOW)..(at + NOISE_WINDOW + 1).min(sizes.len());
            window.clear();
            window.extend_from_slice(&sizes[span]);
            let middle = window.len() / 2;
            *window.select_nth_unstable_by(middle, f32::total_cmp).1
        })
        .collect()
}

pub(crate) fn tremble(body: &Body, poses: &[HumanPose], bones: &[HumanBone]) -> f32 {
    let spline = Spline::low_pass(poses.len(), VOLUNTARY_HERTZ);
    let trembles = PARALLEL.map(bones, |bone| {
        let turns = turns_of(body, poses, *bone);
        let sizes: Vec<f32> = Value::smoothed(&spline, &turns)
            .into_iter()
            .zip(&turns)
            .map(|(smooth, turn)| Value::apart(smooth, *turn))
            .collect();
        noise(&sizes).iter().sum::<f32>() / sizes.len() as f32
    });
    trembles.iter().sum::<f32>() / trembles.len().max(1) as f32
}

fn unpop<T: Value>(series: &mut [T], least: f32) {
    let count = series.len();
    for length in 1..=LONGEST_POP {
        for first in 1..count.saturating_sub(length) {
            let after = first + length;
            let (before, beyond) = (series[first - 1], series[after]);
            let healed =
                |at: usize| before.toward(beyond, (at + 1 - first) as f32 / (length + 1) as f32);
            let leap = (first..after)
                .map(|at| healed(at).apart(series[at]))
                .fold(f32::MAX, f32::min);
            let step = |from: usize, to: usize| match to < count {
                true => series[from].apart(series[to]),
                false => 0.0,
            };
            let usual = before
                .apart(beyond)
                .max(step(first.saturating_sub(2), first - 1))
                .max(step(after, after + 1));
            if leap > least && leap > POP_RATIO * usual {
                for (step, value) in series[first..after].iter_mut().enumerate() {
                    *value = healed(first + step);
                }
            }
        }
    }
}
