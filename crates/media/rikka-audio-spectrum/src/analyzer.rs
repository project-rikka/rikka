use std::f32::consts::TAU;

use rikka_fft::RealFft;

use crate::{Frame, Signal};

const SIZES: [usize; 3] = [2048, 4096, 8192];
const LONGEST: usize = SIZES[SIZES.len() - 1];
const LEAST_BINS: f32 = 2.0;
const LOWEST: f32 = 20.0;
const SHY_OF_NYQUIST: f32 = 0.95;
const NARROWEST: f32 = 1.01;
const TILT_PER_OCTAVE: f32 = 3.0;
const PIVOT: f32 = 1_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bands {
    pub count: usize,
    pub lowest: f32,
    pub highest: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Channels {
    #[default]
    Mono,
    Stereo,
}

pub struct Analyzer {
    rate: u32,
    bands: Bands,
    channels: Channels,
    history: Vec<Frame>,
    at: usize,
    unheard: bool,
    resolutions: Vec<Resolution>,
    reach: usize,
    plan: Vec<Band>,
    signal: Vec<f32>,
    magnitudes: Vec<f32>,
}

struct Resolution {
    fft: RealFft,
    window: Vec<f32>,
    gain: f32,
    windowed: Vec<f32>,
    spectrum: Vec<f32>,
    used: bool,
}

struct Band {
    resolution: usize,
    low: f32,
    high: f32,
    tilt: f32,
}

impl Bands {
    fn within(self, rate: u32, channels: Channels) -> Bands {
        let count = channels.bars(self.count);
        let floor = LOWEST * NARROWEST;
        let edge = (rate as f32 / 2.0 * SHY_OF_NYQUIST).max(floor);
        let highest = finite_or(self.highest, edge).clamp(floor, edge);
        let lowest = finite_or(self.lowest, LOWEST).clamp(LOWEST, highest / NARROWEST);
        Bands {
            count,
            lowest,
            highest,
        }
    }
}

fn finite_or(value: f32, fallback: f32) -> f32 {
    match value.is_finite() {
        true => value,
        false => fallback,
    }
}

impl Channels {
    #[must_use]
    pub fn bars(self, asked: usize) -> usize {
        match self {
            Channels::Mono => asked.max(1),
            Channels::Stereo => asked.max(2).next_multiple_of(2),
        }
    }

    fn sides(self) -> usize {
        match self {
            Channels::Mono => 1,
            Channels::Stereo => 2,
        }
    }
}

impl Analyzer {
    #[must_use]
    pub fn new(bands: Bands, channels: Channels, rate: u32) -> Analyzer {
        let rate = rate.max(1);
        let bands = bands.within(rate, channels);
        let mut resolutions: Vec<Resolution> = SIZES.into_iter().map(Resolution::new).collect();
        let plan = planned(bands, channels, rate);
        for band in &plan {
            resolutions[band.resolution].used = true;
        }
        let reach = resolutions
            .iter()
            .filter(|resolution| resolution.used)
            .map(|resolution| resolution.window.len())
            .max()
            .unwrap_or(LONGEST);
        Analyzer {
            rate,
            bands,
            channels,
            history: vec![[0.0; 2]; LONGEST],
            at: 0,
            unheard: false,
            resolutions,
            reach,
            plan,
            signal: vec![0.0; LONGEST],
            magnitudes: vec![0.0; bands.count],
        }
    }

    #[must_use]
    pub fn fits(&self, bands: Bands, channels: Channels, rate: u32) -> bool {
        let rate = rate.max(1);
        self.rate == rate && self.channels == channels && self.bands == bands.within(rate, channels)
    }

    #[must_use]
    pub fn bands(&self) -> Bands {
        self.bands
    }

    #[must_use]
    pub fn channels(&self) -> Channels {
        self.channels
    }

    #[must_use]
    pub fn rate(&self) -> u32 {
        self.rate
    }

    pub fn hear(&mut self, frames: &[Frame]) {
        if frames.is_empty() {
            return;
        }
        for frame in &frames[frames.len().saturating_sub(LONGEST)..] {
            self.history[self.at] = *frame;
            self.at = (self.at + 1) % LONGEST;
        }
        self.unheard = true;
    }

    pub fn analyse(&mut self) -> &[f32] {
        if std::mem::take(&mut self.unheard) {
            match self.channels {
                Channels::Mono => self.analyse_side(Signal::Mix),
                Channels::Stereo => {
                    self.analyse_side(Signal::Left);
                    self.analyse_side(Signal::Right);
                }
            }
        }
        &self.magnitudes
    }

    fn analyse_side(&mut self, side: Signal) {
        let (older, newer) = self.history.split_at(self.at);
        let skipped = LONGEST - self.reach;
        let heard = newer.iter().chain(older).skip(skipped);
        for (sample, frame) in self.signal[skipped..].iter_mut().zip(heard) {
            *sample = side.of(*frame);
        }
        for resolution in self.resolutions.iter_mut().filter(|it| it.used) {
            resolution.transform(&self.signal);
        }
        let half = self.plan.len();
        for (index, band) in self.plan.iter().enumerate() {
            let slot = match side {
                Signal::Mix => index,
                Signal::Left => half - 1 - index,
                Signal::Right => half + index,
            };
            self.magnitudes[slot] = self.resolutions[band.resolution].level(band);
        }
    }
}

impl Resolution {
    fn new(size: usize) -> Resolution {
        let window: Vec<f32> = (0..size)
            .map(|index| 0.5 - 0.5 * (TAU * index as f32 / size as f32).cos())
            .collect();
        let gain = 2.0 / window.iter().sum::<f32>();
        Resolution {
            fft: RealFft::new(size),
            window,
            gain,
            windowed: vec![0.0; size],
            spectrum: vec![0.0; size],
            used: false,
        }
    }

    fn transform(&mut self, signal: &[f32]) {
        let recent = &signal[signal.len() - self.window.len()..];
        for ((windowed, sample), weight) in self.windowed.iter_mut().zip(recent).zip(&self.window) {
            *windowed = sample * weight;
        }
        self.fft.forward_ordered(&self.windowed, &mut self.spectrum);
    }

    fn level(&self, band: &Band) -> f32 {
        let bins = self.spectrum.as_chunks::<2>().0;
        let last_bin = bins.len() - 1;
        let magnitude = |bin: usize| {
            let [real, imaginary] = bins[bin.clamp(1, last_bin)];
            real.hypot(imaginary)
        };
        let first = band.low.ceil() as usize;
        let last = band.high.floor() as usize;
        let peak = match first <= last {
            true => (first..=last).map(magnitude).fold(0.0, f32::max),
            false => {
                let center = (band.low * band.high).sqrt();
                let below = center.floor();
                let toward = center - below;
                let below = below as usize;
                magnitude(below) * (1.0 - toward) + magnitude(below + 1) * toward
            }
        };
        peak * self.gain * band.tilt
    }
}

fn planned(bands: Bands, channels: Channels, rate: u32) -> Vec<Band> {
    let count = bands.count / channels.sides();
    let span = bands.highest / bands.lowest;
    let rate = rate as f32;
    (0..count)
        .map(|index| {
            let low = bands.lowest * span.powf(index as f32 / count as f32);
            let high = bands.lowest * span.powf((index + 1) as f32 / count as f32);
            let resolution = SIZES
                .iter()
                .position(|size| (high - low) * *size as f32 / rate >= LEAST_BINS)
                .unwrap_or(SIZES.len() - 1);
            let bin = |hertz: f32| hertz * SIZES[resolution] as f32 / rate;
            let octaves_from_pivot = ((low * high).sqrt() / PIVOT).log2();
            Band {
                resolution,
                low: bin(low),
                high: bin(high),
                tilt: 10.0_f32.powf(TILT_PER_OCTAVE * octaves_from_pivot / 20.0),
            }
        })
        .collect()
}

impl std::fmt::Debug for Analyzer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Analyzer")
            .field("rate", &self.rate)
            .field("bands", &self.bands)
            .field("channels", &self.channels)
            .finish_non_exhaustive()
    }
}
