use std::ops::Range;

use animator_body::rotation_vector;
use animator_solve::{Band, BandFactor};
use rikka_model_core::glam::{Quat, Vec3};

use crate::FRAMES_PER_SECOND;

const JERK: [f64; 4] = [-1.0, 3.0, -3.0, 1.0];
const JERK_WIDTH: usize = JERK.len() - 1;

pub(crate) trait Value: Copy + Send + Sync {
    fn offset_to(self, other: Self) -> Vec3;

    fn moved(self, offset: Vec3) -> Self;

    fn filtered(series: &[Self], filter: impl Fn(&[f32]) -> Vec<f32>) -> Vec<Self>;

    fn smoothed(spline: &Spline, series: &[Self]) -> Vec<Self> {
        Self::filtered(series, |values| spline.scalars(values))
    }

    fn toward(self, other: Self, share: f32) -> Self {
        match share {
            0.0 => self,
            _ => self.moved(self.offset_to(other) * share),
        }
    }

    fn apart(self, other: Self) -> f32 {
        self.offset_to(other).length()
    }
}

impl Value for Vec3 {
    fn offset_to(self, other: Self) -> Vec3 {
        other - self
    }

    fn moved(self, offset: Vec3) -> Self {
        self + offset
    }

    fn filtered(series: &[Self], filter: impl Fn(&[f32]) -> Vec<f32>) -> Vec<Self> {
        by_lane(series, |value| value.to_array(), Vec3::from_array, filter)
    }
}

impl Value for Quat {
    fn offset_to(self, other: Self) -> Vec3 {
        rotation_vector(self.inverse() * other)
    }

    fn moved(self, offset: Vec3) -> Self {
        (self * Quat::from_scaled_axis(offset)).normalize()
    }

    fn filtered(series: &[Self], filter: impl Fn(&[f32]) -> Vec<f32>) -> Vec<Self> {
        by_lane(
            &aligned(series),
            |turn| turn.to_array(),
            Quat::from_array,
            filter,
        )
        .into_iter()
        .zip(series)
        .map(|(filtered, turn)| match filtered.length() > f32::EPSILON {
            true => filtered.normalize(),
            false => *turn,
        })
        .collect()
    }
}

fn by_lane<T: Copy, const N: usize>(
    series: &[T],
    split: impl Fn(T) -> [f32; N],
    join: impl Fn([f32; N]) -> T,
    filter: impl Fn(&[f32]) -> Vec<f32>,
) -> Vec<T> {
    let lanes: [Vec<f32>; N] = std::array::from_fn(|lane| {
        let values: Vec<f32> = series.iter().map(|value| split(*value)[lane]).collect();
        filter(&values)
    });
    (0..series.len())
        .map(|at| join(std::array::from_fn(|lane| lanes[lane][at])))
        .collect()
}

pub(crate) fn aligned(turns: &[Quat]) -> Vec<Quat> {
    let mut aligned: Vec<Quat> = Vec::with_capacity(turns.len());
    for turn in turns {
        let turn = turn.normalize();
        aligned.push(match aligned.last() {
            Some(before) if before.dot(turn) < 0.0 => -turn,
            _ => turn,
        });
    }
    aligned
}

pub(crate) struct Spline {
    weights: Vec<f64>,
    factor: Option<BandFactor>,
}

impl Spline {
    pub(crate) fn new(weights: Vec<f64>, stiffness: f64) -> Self {
        let count = weights.len();
        let mut band = Band::new(count, JERK_WIDTH);
        for (at, weight) in weights.iter().enumerate() {
            band.add(at, at, *weight);
        }
        add_jerk(&mut band, count, stiffness);
        Self {
            weights,
            factor: band.factored(),
        }
    }

    pub(crate) fn low_pass(count: usize, hertz: f32) -> Self {
        Self::new(vec![1.0; count], stiffness_for(hertz))
    }

    pub(crate) fn scalars(&self, values: &[f32]) -> Vec<f32> {
        let right = values
            .iter()
            .zip(&self.weights)
            .map(|(value, weight)| f64::from(*value) * weight)
            .collect();
        match &self.factor {
            Some(factor) => factor
                .solve(right)
                .into_iter()
                .map(|value| value as f32)
                .collect(),
            None => values.to_vec(),
        }
    }
}

pub(crate) fn add_jerk(band: &mut Band, count: usize, stiffness: f64) {
    for first in 0..count.saturating_sub(JERK_WIDTH) {
        for (one, factor) in JERK.iter().enumerate() {
            for (two, other) in JERK.iter().enumerate().take(one + 1) {
                band.add(first + one, first + two, stiffness * factor * other);
            }
        }
    }
}

pub(crate) fn stiffness_for(hertz: f32) -> f64 {
    let half_turn = std::f64::consts::PI * f64::from(hertz / FRAMES_PER_SECOND);
    (2.0 * half_turn.sin()).powi(-6)
}

pub(crate) fn spans(count: usize, holds: impl Fn(usize) -> bool) -> Vec<Range<usize>> {
    let mut spans: Vec<Range<usize>> = Vec::new();
    for at in (0..count).filter(|at| holds(*at)) {
        match spans.last_mut() {
            Some(span) if span.end == at => span.end += 1,
            _ => spans.push(at..at + 1),
        }
    }
    spans
}

pub(crate) fn box_mean(values: &[f32], radius: usize) -> Vec<f32> {
    let mut sums = Vec::with_capacity(values.len() + 1);
    sums.push(0.0f64);
    for value in values {
        sums.push(sums[sums.len() - 1] + f64::from(*value));
    }
    (0..values.len())
        .map(|at| {
            let (from, to) = (
                at.saturating_sub(radius),
                (at + radius + 1).min(values.len()),
            );
            ((sums[to] - sums[from]) / (to - from) as f64) as f32
        })
        .collect()
}

pub(crate) fn envelope(values: &[f32], radius: usize) -> Vec<f32> {
    let widest: Vec<f32> = (0..values.len())
        .map(|at| {
            let span = at.saturating_sub(2 * radius)..(at + 2 * radius + 1).min(values.len());
            values[span].iter().copied().fold(f32::MIN, f32::max)
        })
        .collect();
    box_mean(&box_mean(&widest, radius), radius)
}

pub(crate) fn sampled<T: Value>(series: &[T], at: f32) -> T {
    let at = at.clamp(0.0, (series.len() - 1) as f32);
    let index = (at as usize).min(series.len().saturating_sub(2));
    let next = (index + 1).min(series.len() - 1);
    series[index].toward(series[next], at - index as f32)
}

pub(crate) fn steps<T: Value>(series: &[T]) -> Vec<Vec3> {
    series
        .windows(2)
        .map(|pair| pair[0].offset_to(pair[1]))
        .collect()
}

pub(crate) fn speeds<T: Value>(series: &[T]) -> Vec<f32> {
    let last = series.len() - 1;
    (0..series.len())
        .map(|at| {
            let (before, after) = (at.saturating_sub(1), (at + 1).min(last));
            series[before].apart(series[after]) / (after - before).max(1) as f32
        })
        .collect()
}

pub(crate) fn softly_capped(offset: Vec3, most: f32) -> Vec3 {
    match offset.try_normalize() {
        Some(along) => along * (most * (offset.length() / most).tanh()),
        None => offset,
    }
}
