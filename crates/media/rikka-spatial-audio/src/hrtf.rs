use std::fmt;
use std::sync::Arc;

use glam::Vec3;
use rikka_resample::{ResampleQuality, Resampler};

use crate::convolve::TAP_ALIGNMENT;
use crate::error::Error;
use crate::hrir::{Hrir, HrirSet, MAX_SAMPLE_RATE};
use crate::locate::{Locator, Selection};

const EARS: usize = 2;

#[derive(Clone)]
pub struct Hrtf {
    prepared: Arc<Prepared>,
}

struct Prepared {
    sample_rate: u32,
    taps: usize,
    responses: Vec<f32>,
    onsets: Vec<[f32; EARS]>,
    locator: Locator,
}

pub(crate) struct Filter {
    pub(crate) reversed: [Vec<f32>; EARS],
}

impl Hrtf {
    pub fn new(set: &HrirSet, sample_rate: u32) -> Result<Hrtf, Error> {
        if sample_rate == 0 || sample_rate > MAX_SAMPLE_RATE {
            return Err(Error::SampleRate(sample_rate));
        }
        let mut converter = Converter::new(set.sample_rate(), sample_rate);
        let converted: Vec<[(f32, Vec<f32>); EARS]> = set
            .measurements()
            .iter()
            .map(|measurement| {
                [&measurement.left, &measurement.right].map(|hrir| converter.convert(hrir))
            })
            .collect();
        let longest = converted
            .iter()
            .flatten()
            .map(|(_, taps)| taps.len())
            .max()
            .unwrap_or(0);
        let taps = longest.div_ceil(TAP_ALIGNMENT) * TAP_ALIGNMENT;
        let mut responses = vec![0.0; converted.len() * EARS * taps];
        let mut onsets = Vec::with_capacity(converted.len());
        for (index, ears) in converted.iter().enumerate() {
            for (ear, (_, response)) in ears.iter().enumerate() {
                let at = (index * EARS + ear) * taps;
                responses[at..at + response.len()].copy_from_slice(response);
            }
            onsets.push(ears.each_ref().map(|(onset, _)| *onset));
        }
        let directions: Vec<Vec3> = set.measurements().iter().map(|m| m.direction).collect();
        Ok(Hrtf {
            prepared: Arc::new(Prepared {
                sample_rate,
                taps,
                responses,
                onsets,
                locator: Locator::new(&directions, set.triangles(), set.neighbours()),
            }),
        })
    }

    pub fn shipped(sample_rate: u32) -> Result<Hrtf, Error> {
        Hrtf::new(&HrirSet::shipped()?, sample_rate)
    }

    #[must_use]
    pub fn sample_rate(&self) -> u32 {
        self.prepared.sample_rate
    }

    #[must_use]
    pub fn taps(&self) -> usize {
        self.prepared.taps
    }

    pub(crate) fn filter(&self) -> Filter {
        Filter {
            reversed: std::array::from_fn(|_| vec![0.0; self.prepared.taps]),
        }
    }

    pub(crate) fn select(&self, direction: Vec3) -> Selection {
        self.prepared.locator.locate(direction)
    }

    pub(crate) fn blend(&self, selection: &Selection, filter: &mut Filter) {
        let prepared = &*self.prepared;
        for (ear, reversed) in filter.reversed.iter_mut().enumerate() {
            reversed.fill(0.0);
            let onset: f32 = selection
                .blend()
                .map(|(measurement, weight)| weight * prepared.onsets[measurement][ear])
                .sum();
            for (measurement, weight) in selection.blend() {
                let at = (measurement * EARS + ear) * prepared.taps;
                let response = &prepared.responses[at..at + prepared.taps];
                let shift = prepared.onsets[measurement][ear] - onset;
                add_shifted(reversed, response, shift, weight);
            }
        }
    }
}

impl fmt::Debug for Hrtf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hrtf")
            .field("sample_rate", &self.prepared.sample_rate)
            .field("taps", &self.prepared.taps)
            .field("measurements", &self.prepared.onsets.len())
            .finish_non_exhaustive()
    }
}

fn add_shifted(reversed: &mut [f32], response: &[f32], shift: f32, weight: f32) {
    let last = reversed.len() - 1;
    let whole = shift.floor();
    let fraction = shift - whole;
    let whole = whole as isize;
    let tap = |index: isize| {
        usize::try_from(index)
            .ok()
            .and_then(|index| response.get(index))
            .copied()
    };
    if fraction == 0.0 {
        for position in 0..reversed.len() {
            if let Some(sample) = tap(position as isize + whole) {
                reversed[last - position] += weight * sample;
            }
        }
        return;
    }
    let coefficients = lagrange(fraction).map(|coefficient| coefficient * weight);
    for position in 0..reversed.len() {
        let base = position as isize + whole;
        let sample: f32 = coefficients
            .iter()
            .enumerate()
            .filter_map(|(offset, coefficient)| {
                Some(coefficient * tap(base + offset as isize - 1)?)
            })
            .sum();
        reversed[last - position] += sample;
    }
}

fn lagrange(t: f32) -> [f32; 4] {
    [
        -t * (t - 1.0) * (t - 2.0) / 6.0,
        (t + 1.0) * (t - 1.0) * (t - 2.0) / 2.0,
        -(t + 1.0) * t * (t - 2.0) / 2.0,
        (t + 1.0) * t * (t - 1.0) / 6.0,
    ]
}

struct Converter {
    from: u32,
    to: u32,
    resampler: Option<Resampler>,
}

impl Converter {
    fn new(from: u32, to: u32) -> Converter {
        let resampler =
            (from != to).then(|| Resampler::with_quality(ResampleQuality::Ultra, from, to, 1));
        Converter {
            from,
            to,
            resampler,
        }
    }

    fn convert(&mut self, hrir: &Hrir) -> (f32, Vec<f32>) {
        let Some(resampler) = &mut self.resampler else {
            return (hrir.onset, hrir.taps.clone());
        };
        let ratio = f64::from(self.to) / f64::from(self.from);
        let mut taps = Vec::with_capacity((hrir.taps.len() as f64 * ratio).ceil() as usize + 1);
        resampler.reset();
        resampler.process(&hrir.taps, &mut taps);
        resampler.flush(&mut taps);
        let scale = (1.0 / ratio) as f32;
        taps.iter_mut().for_each(|tap| *tap *= scale);
        ((f64::from(hrir.onset) * ratio) as f32, taps)
    }
}
