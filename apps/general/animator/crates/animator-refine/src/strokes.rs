use std::ops::Range;

use animator_solve::smoothstep;
use rikka_model_core::glam::Vec3;

use crate::series::{Spline, Value, box_mean, sampled, steps};

const SHORTEST: usize = 4;
const LEAST_SPEED: f32 = 0.003;
const LEAST_TRAVEL: f32 = 0.035;
const ABRUPT: f32 = 0.7;
const ABRUPT_FLOOR: f32 = 0.0015;
const NEARBY: usize = 8;
const DIP: f32 = 0.35;
const DIP_REACH: usize = 3;
const RISE: (f32, f32) = (0.35, 8.0);
const FALL: (f32, f32) = (0.45, 10.0);
const EXCESS: (f32, f32) = (0.06, 0.16);
const MOST_HURRIED: f32 = 2.0;
const CORNER_HERTZ: f32 = 5.0;
const CORNER_REACH: usize = 4;
const LANDING: usize = 4;

struct Stroke {
    steps: Range<usize>,
    speeds: Vec<f32>,
    eased: Vec<f32>,
    share: f32,
    corners: [Option<usize>; 2],
}

fn loudest(speeds: &[f32], span: Range<usize>) -> f32 {
    speeds[span.start..span.end.min(speeds.len())]
        .iter()
        .copied()
        .fold(0.0, f32::max)
}

fn corners(steps: &[Vec3], speeds: &[f32]) -> Vec<bool> {
    let count = steps.len();
    (0..=count)
        .map(|at| {
            let before = at.checked_sub(1).map_or(Vec3::ZERO, |at| steps[at]);
            let after = steps.get(at).copied().unwrap_or(Vec3::ZERO);
            let nearby = loudest(speeds, at.saturating_sub(NEARBY)..at + NEARBY);
            (1..count).contains(&at) && before.distance(after) > ABRUPT * nearby + ABRUPT_FLOOR
        })
        .collect()
}

fn dips(speeds: &[f32], at: usize) -> bool {
    let own = speeds[at];
    let near = at.saturating_sub(DIP_REACH)..(at + DIP_REACH + 1).min(speeds.len());
    own <= DIP * loudest(speeds, at.saturating_sub(NEARBY)..at)
        && own <= DIP * loudest(speeds, at + 1..at + 1 + NEARBY)
        && speeds[near].iter().all(|speed| own <= *speed)
}

fn strokes(steps: &[Vec3]) -> Vec<Stroke> {
    let speeds: Vec<f32> = steps.iter().map(|step| step.length()).collect();
    let corners = corners(steps, &speeds);
    let mut found = Vec::new();
    let mut first = 0;
    for at in 1..=steps.len() {
        if at == steps.len() || corners[at] || dips(&speeds, at) {
            found.extend(stroke(steps, &speeds, &corners, first..at));
            first = at;
        }
    }
    found
}

fn stroke(steps: &[Vec3], speeds: &[f32], corners: &[bool], span: Range<usize>) -> Option<Stroke> {
    let corners = [span.start, span.end].map(|at| corners[at].then_some(at));
    let length = span.len();
    let own = &speeds[span.clone()];
    let travel: f32 = own.iter().sum();
    if length < SHORTEST
        || corners == [None; 2]
        || travel < LEAST_TRAVEL
        || travel < LEAST_SPEED * length as f32
    {
        return None;
    }
    let peak = loudest(own, 0..length);
    let carried = |outside: usize, inside: usize| {
        let (outside, inside) = (steps[outside], steps[inside]);
        let agreement = outside.normalize_or_zero().dot(inside.normalize_or_zero());
        outside.length().min(peak) * agreement.max(0.0)
    };
    let ramp = |corner: Option<usize>, (share, most): (f32, f32), from: f32, frames: f32| {
        if corner.is_none() {
            return f32::MAX;
        }
        let within = (share * length as f32).clamp(1.0, most);
        from + (peak - from) * smoothstep((0.0, within), frames)
    };
    let entering = corners[0].map_or(0.0, |at| carried(at - 1, at));
    let leaving = corners[1].map_or(0.0, |at| carried(at, at - 1));
    let clipped: Vec<f32> = own
        .iter()
        .enumerate()
        .map(|(at, speed)| {
            let (since, left) = (at as f32 + 0.5, (length - at) as f32 - 0.5);
            speed
                .min(ramp(corners[0], RISE, entering, since))
                .min(ramp(corners[1], FALL, leaving, left))
        })
        .collect();
    let kept: f32 = clipped.iter().sum();
    let share = smoothstep(EXCESS, 1.0 - kept / travel);
    if share <= 0.0 || kept <= f32::EPSILON {
        return None;
    }
    let hurry = travel / kept;
    let bearable = ((MOST_HURRIED - 1.0) / (hurry - 1.0)).min(1.0);
    Some(Stroke {
        eased: own
            .iter()
            .zip(&clipped)
            .map(|(speed, clipped)| speed + (clipped * hurry - speed) * bearable)
            .collect(),
        speeds: own.to_vec(),
        steps: span,
        share,
        corners,
    })
}

impl Stroke {
    fn times(&self, strength: f32) -> Vec<f32> {
        let strength = strength * self.share;
        let (mut step, mut passed, mut due) = (0, 0.0, 0.0);
        self.speeds
            .iter()
            .zip(&self.eased)
            .take(self.speeds.len() - 1)
            .map(|(speed, eased)| {
                due += speed + (eased - speed) * strength;
                while step + 1 < self.speeds.len() && passed + self.speeds[step] < due {
                    passed += self.speeds[step];
                    step += 1;
                }
                let within = (due - passed) / self.speeds[step].max(f32::EPSILON);
                step as f32 + within.clamp(0.0, 1.0)
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Evenness {
    moving: usize,
    mechanical: f32,
}

impl Evenness {
    pub(crate) fn of<T: Value>(series: &[T]) -> Self {
        let steps = steps(series);
        Self {
            moving: steps
                .iter()
                .filter(|step| step.length() >= LEAST_SPEED)
                .count(),
            mechanical: strokes(&steps)
                .iter()
                .map(|stroke| stroke.share * stroke.steps.len() as f32)
                .sum(),
        }
    }

    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            moving: self.moving + other.moving,
            mechanical: self.mechanical + other.mechanical,
        }
    }

    pub(crate) fn share(self) -> f32 {
        (self.mechanical / self.moving.max(1) as f32).min(1.0)
    }
}

pub(crate) fn rounding(count: usize) -> Spline {
    Spline::low_pass(count, CORNER_HERTZ)
}

pub(crate) fn humanized<T: Value>(
    series: &[T],
    rounding: &Spline,
    strength: f32,
    falls: &[Range<usize>],
) -> Option<Vec<T>> {
    let mut strokes = strokes(&steps(series));
    strokes.retain(|stroke| {
        falls.iter().all(|fall| {
            stroke.steps.end + LANDING <= fall.start || fall.end + LANDING <= stroke.steps.start
        })
    });
    if strokes.is_empty() {
        return None;
    }
    let mut timed = series.to_vec();
    let mut round = vec![0.0f32; series.len()];
    for stroke in &strokes {
        let from = stroke.steps.start;
        for (value, time) in timed[from + 1..].iter_mut().zip(stroke.times(strength)) {
            *value = sampled(series, from as f32 + time);
        }
        for corner in stroke.corners.into_iter().flatten() {
            let reach =
                corner.saturating_sub(CORNER_REACH)..=(corner + CORNER_REACH).min(series.len() - 1);
            for share in &mut round[reach] {
                *share = share.max(strength * stroke.share);
            }
        }
    }
    let smooth = T::smoothed(rounding, &timed);
    Some(
        timed
            .iter()
            .zip(smooth)
            .zip(box_mean(&round, CORNER_REACH))
            .map(|((value, smooth), share)| value.toward(smooth, share))
            .collect(),
    )
}
