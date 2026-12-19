use std::time::Duration;

use crate::{Frame, Sensitivity};

const SPANS_KEPT: usize = 3;
const HYSTERESIS: f32 = 0.05;
const HEADROOM: f32 = 0.9;
const RELEASE: f32 = 1.5;
const QUIET: f32 = 1e-4;
const MOST_GAIN: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Signal {
    Mix,
    Left,
    Right,
}

pub struct Scope {
    span: usize,
    history: Vec<Frame>,
    at: usize,
    filled: usize,
    level: f32,
}

pub struct Sweep<'a> {
    scope: &'a Scope,
    start: f32,
    gain: f32,
    peak: f32,
}

impl Signal {
    pub(crate) fn of(self, [left, right]: Frame) -> f32 {
        match self {
            Signal::Mix => (left + right) * 0.5,
            Signal::Left => left,
            Signal::Right => right,
        }
    }
}

impl Scope {
    #[must_use]
    pub fn new(rate: u32, span: Duration) -> Scope {
        let span = ((rate as f32 * span.as_secs_f32()).round() as usize).max(2);
        Scope {
            span,
            history: vec![[0.0; 2]; span * SPANS_KEPT],
            at: 0,
            filled: 0,
            level: 0.0,
        }
    }

    pub fn hear(&mut self, frames: &[Frame]) {
        let kept = self.history.len();
        for frame in &frames[frames.len().saturating_sub(kept)..] {
            self.history[self.at] = *frame;
            self.at = (self.at + 1) % kept;
        }
        self.filled = (self.filled + frames.len()).min(kept);
    }

    pub fn sweep(&mut self, sensitivity: Sensitivity, elapsed: Duration) -> Sweep<'_> {
        let start = self.trigger();
        let first = start.floor() as usize;
        let peak = (first..self.filled.min(first + self.span))
            .map(|index| {
                let [left, right] = self.frame(index);
                left.abs().max(right.abs())
            })
            .fold(0.0, f32::max);
        self.level = match peak >= self.level {
            true => peak,
            false => peak + (self.level - peak) * (-elapsed.as_secs_f32() / RELEASE).exp(),
        };
        let gain = match sensitivity {
            Sensitivity::Auto => (HEADROOM / self.level.max(QUIET)).min(MOST_GAIN),
            Sensitivity::Fixed(decibels) => 10.0_f32.powf(decibels / 20.0),
        };
        Sweep {
            scope: self,
            start,
            gain,
            peak,
        }
    }

    fn frame(&self, index: usize) -> Frame {
        let kept = self.history.len();
        let oldest = (self.at + kept - self.filled) % kept;
        self.history[(oldest + index.min(self.filled.saturating_sub(1))) % kept]
    }

    fn sample(&self, signal: Signal, position: f32) -> f32 {
        let below = position.floor();
        let toward = position - below;
        let below = below as usize;
        signal.of(self.frame(below)) * (1.0 - toward) + signal.of(self.frame(below + 1)) * toward
    }

    fn trigger(&self) -> f32 {
        if self.filled <= self.span {
            return 0.0;
        }
        let latest = self.filled - self.span;
        let mix = |index: usize| Signal::Mix.of(self.frame(index));
        let threshold = (0..self.filled)
            .map(|index| mix(index).abs())
            .fold(0.0, f32::max)
            * HYSTERESIS;
        let mut armed = false;
        let mut found = None;
        let mut before = mix(0);
        for index in 1..=latest {
            let sample = mix(index);
            if sample < -threshold {
                armed = true;
            }
            if armed && before < 0.0 && sample >= 0.0 {
                found = Some(index as f32 - 1.0 + before / (before - sample));
                armed = false;
            }
            before = sample;
        }
        found.unwrap_or(latest as f32)
    }
}

impl Sweep<'_> {
    #[must_use]
    pub fn is_silent(&self) -> bool {
        self.peak < QUIET
    }

    pub fn trace(&self, signal: Signal, out: &mut [f32]) {
        let scope = self.scope;
        let available = (scope.filled as f32 - self.start).min(scope.span as f32) - 1.0;
        if out.len() < 2 || available < 1.0 || self.is_silent() {
            out.fill(0.0);
            return;
        }
        let last = (out.len() - 1) as f32;
        for (index, point) in out.iter_mut().enumerate() {
            let position = self.start + index as f32 / last * available;
            *point = (scope.sample(signal, position) * self.gain).clamp(-1.0, 1.0);
        }
    }
}

impl std::fmt::Debug for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scope")
            .field("span", &self.span)
            .field("filled", &self.filled)
            .finish_non_exhaustive()
    }
}

impl std::fmt::Debug for Sweep<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sweep")
            .field("start", &self.start)
            .field("gain", &self.gain)
            .finish_non_exhaustive()
    }
}
