use std::ops::Range;

use crate::series::{Spline, spans, stiffness_for};

const RESTING_SPEED: f32 = 0.25;
const FEWEST_RESTS: usize = 10;
const DEEPEST: f32 = 0.12;
const ALOFT: f32 = 0.03;
const LONGEST_FLIGHT: usize = 27;
const SHORTEST_LEAP: usize = 4;
pub(crate) const LEAST_LEAP: f32 = 0.015;
const SEATED: f32 = 0.55;
const FLOOR_HERTZ: f32 = 1.0;
const UNKNOWN: f64 = 0.01;
const LOW_RADIUS: usize = 4;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Stance {
    pub(crate) sole: f32,
    pub(crate) speed: f32,
    pub(crate) hips: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Ground {
    pub(crate) floor: Vec<f32>,
    pub(crate) flights: Vec<Range<usize>>,
    pub(crate) bears: Vec<bool>,
}

impl Ground {
    pub(crate) fn new(stances: &[Stance]) -> Self {
        let level = level(stances);
        let flights = flights(stances, level);
        let mut bears: Vec<bool> = stances
            .iter()
            .map(|stance| {
                let off = (stance.sole - level).abs();
                off <= ALOFT || (off <= DEEPEST && stance.hips - level >= SEATED)
            })
            .collect();
        for flight in &flights {
            bears[flight.clone()].fill(false);
        }
        Self {
            floor: floor(stances, &bears, level),
            flights,
            bears,
        }
    }

    pub(crate) fn leaps(&self) -> impl Iterator<Item = &Range<usize>> {
        self.flights
            .iter()
            .filter(|flight| flight.len() >= SHORTEST_LEAP)
            .filter(|flight| flight.start > 0 && flight.end < self.floor.len())
    }
}

fn level(stances: &[Stance]) -> f32 {
    let mut rests: Vec<f32> = stances
        .iter()
        .filter(|stance| stance.speed < RESTING_SPEED)
        .map(|stance| stance.sole)
        .collect();
    if rests.len() < FEWEST_RESTS {
        return 0.0;
    }
    let middle = rests.len() / 2;
    let level = *rests.select_nth_unstable_by(middle, f32::total_cmp).1;
    match level.abs() <= DEEPEST {
        true => level,
        false => 0.0,
    }
}

fn flights(stances: &[Stance], level: f32) -> Vec<Range<usize>> {
    let mut flights = spans(stances.len(), |at| stances[at].sole - level > ALOFT);
    flights.retain(|span| flies(stances, span));
    flights
}

fn flies(stances: &[Stance], span: &Range<usize>) -> bool {
    if span.len() < SHORTEST_LEAP {
        return true;
    }
    if span.len() > LONGEST_FLIGHT || span.start == 0 || span.end == stances.len() {
        return false;
    }
    let hips: Vec<f32> = stances[span.start - 1..=span.end]
        .iter()
        .map(|stance| stance.hips)
        .collect();
    rises(&hips).into_iter().any(|rise| rise >= LEAST_LEAP)
}

pub(crate) fn rises(heights: &[f32]) -> Vec<f32> {
    let last = heights.len() - 1;
    let (from, to) = (heights[0], heights[last]);
    heights
        .iter()
        .enumerate()
        .map(|(at, height)| height - (from + (to - from) * at as f32 / last as f32))
        .collect()
}

fn floor(stances: &[Stance], bears: &[bool], level: f32) -> Vec<f32> {
    let count = stances.len();
    let heights: Vec<f32> = (0..count)
        .map(|at| match bears[at] {
            true => (at.saturating_sub(LOW_RADIUS)..(at + LOW_RADIUS + 1).min(count))
                .filter(|near| bears[*near])
                .map(|near| stances[near].sole)
                .fold(f32::MAX, f32::min),
            false => level,
        })
        .collect();
    let weights = bears
        .iter()
        .map(|bears| if *bears { 1.0 } else { UNKNOWN })
        .collect();
    Spline::new(weights, stiffness_for(FLOOR_HERTZ)).scalars(&heights)
}
