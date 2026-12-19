use std::time::Duration;

const LONGEST_STEP: f32 = 0.1;
const SMOOTHING_SPAN: f32 = 0.2;
const SLOWEST_FALL: f32 = 0.6;
const FASTEST_FALL: f32 = 40.0;
const PEAK_HOLD: f32 = 0.45;
const PEAK_FALL_SHARE: f32 = 0.4;
const NARROW_SPREAD: f32 = 4.0;
const WIDE_SPREAD: f32 = 1.12;
const AUTO_HEADROOM: f32 = 0.9;
const AUTO_LOWER: f32 = 24.0;
const AUTO_RAISE: f32 = 3.0;
const AUTO_LEAST: f32 = -30.0;
const AUTO_MOST: f32 = 40.0;
const AUDIBLE: f32 = -70.0;
const SILENT: f32 = -200.0;
const STILL: f32 = 1e-3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sensitivity {
    Auto,
    Fixed(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub sensitivity: Sensitivity,
    pub range: f32,
    pub smoothing: f32,
    pub fall: f32,
    pub spread: f32,
}

#[derive(Debug, Default)]
pub struct Dynamics {
    tuning: Tuning,
    gain: f32,
    targets: Vec<f32>,
    bars: Vec<Bar>,
    values: Vec<f32>,
    peaks: Vec<f32>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Bar {
    smoothed: f32,
    speed: f32,
    held: f32,
    peak_speed: f32,
}

impl Default for Tuning {
    fn default() -> Tuning {
        Tuning {
            sensitivity: Sensitivity::Auto,
            range: 60.0,
            smoothing: 0.4,
            fall: 0.5,
            spread: 0.0,
        }
    }
}

impl Tuning {
    fn gravity(self) -> f32 {
        SLOWEST_FALL * (FASTEST_FALL / SLOWEST_FALL).powf(self.fall.clamp(0.0, 1.0))
    }

    fn spread_ratio(self) -> Option<f32> {
        let spread = self.spread.clamp(0.0, 1.0);
        (spread > 0.0).then(|| NARROW_SPREAD * (WIDE_SPREAD / NARROW_SPREAD).powf(spread))
    }

    fn range(self) -> f32 {
        match self.range.is_finite() {
            true => self.range.max(1.0),
            false => Tuning::default().range,
        }
    }
}

impl Dynamics {
    #[must_use]
    pub fn new(tuning: Tuning) -> Dynamics {
        Dynamics {
            tuning,
            gain: initial_gain(tuning.sensitivity),
            ..Dynamics::default()
        }
    }

    pub fn retune(&mut self, tuning: Tuning) {
        if let Sensitivity::Fixed(gain) = tuning.sensitivity {
            self.gain = gain;
        }
        self.tuning = tuning;
    }

    #[must_use]
    pub fn tuning(&self) -> Tuning {
        self.tuning
    }

    #[must_use]
    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn advance(&mut self, magnitudes: &[f32], elapsed: Duration) -> &[f32] {
        let step = elapsed.as_secs_f32().min(LONGEST_STEP);
        self.scale(magnitudes, step);
        self.spread();
        self.follow(step);
        &self.values
    }

    pub fn settle(&mut self, levels: &[f32], elapsed: Duration) -> &[f32] {
        let step = elapsed.as_secs_f32().min(LONGEST_STEP);
        self.targets.clear();
        self.targets.extend(levels.iter().map(|level| unit(*level)));
        self.spread();
        self.follow(step);
        &self.values
    }

    #[must_use]
    pub fn values(&self) -> &[f32] {
        &self.values
    }

    #[must_use]
    pub fn peaks(&self) -> &[f32] {
        &self.peaks
    }

    #[must_use]
    pub fn is_still(&self) -> bool {
        let shown = self.values.iter().zip(&self.peaks);
        self.targets
            .iter()
            .zip(shown)
            .all(|(target, (value, peak))| {
                (value - target).abs() < STILL && (peak - value).abs() < STILL
            })
    }

    fn scale(&mut self, magnitudes: &[f32], step: f32) {
        let range = self.tuning.range();
        let loudness = |magnitude: f32| match magnitude > 0.0 {
            true => 20.0 * magnitude.log10(),
            false => SILENT,
        };
        let gain = self.gain;
        let heights = magnitudes
            .iter()
            .map(|magnitude| (loudness(*magnitude) + gain + range) / range);
        self.targets.clear();
        self.targets.extend(heights);
        if self.tuning.sensitivity == Sensitivity::Auto {
            let tallest = self.targets.iter().copied().fold(0.0, f32::max);
            let audible = magnitudes
                .iter()
                .any(|magnitude| loudness(*magnitude) > AUDIBLE);
            if tallest > 1.0 {
                self.gain -= AUTO_LOWER * step * tallest;
            } else if audible && tallest < AUTO_HEADROOM {
                self.gain += AUTO_RAISE * step;
            }
            self.gain = self.gain.clamp(AUTO_LEAST, AUTO_MOST);
        }
        for target in &mut self.targets {
            *target = unit(*target);
        }
    }

    fn spread(&mut self) {
        let Some(ratio) = self.tuning.spread_ratio() else {
            return;
        };
        let mut carried = 0.0;
        for target in &mut self.targets {
            *target = target.max(carried);
            carried = *target / ratio;
        }
        let mut carried = 0.0;
        for target in self.targets.iter_mut().rev() {
            *target = target.max(carried);
            carried = *target / ratio;
        }
    }

    fn follow(&mut self, step: f32) {
        let count = self.targets.len();
        self.bars.resize(count, Bar::default());
        self.values.resize(count, 0.0);
        self.peaks.resize(count, 0.0);
        let span = self.tuning.smoothing.clamp(0.0, 1.0) * SMOOTHING_SPAN;
        let keep = match span > 0.0 {
            true => (-step / span).exp(),
            false => 0.0,
        };
        let gravity = self.tuning.gravity();
        let columns = self.bars.iter_mut().zip(&self.targets);
        let shown = self.values.iter_mut().zip(&mut self.peaks);
        for ((bar, target), (value, peak)) in columns.zip(shown) {
            bar.smoothed = target + (bar.smoothed - target) * keep;
            if bar.smoothed >= *value {
                *value = bar.smoothed;
                bar.speed = 0.0;
            } else {
                bar.speed += gravity * step;
                *value = (*value - bar.speed * step).max(bar.smoothed);
            }
            if *value >= *peak {
                *peak = *value;
                bar.held = PEAK_HOLD;
                bar.peak_speed = 0.0;
            } else if bar.held > 0.0 {
                bar.held -= step;
            } else {
                bar.peak_speed += gravity * PEAK_FALL_SHARE * step;
                *peak = (*peak - bar.peak_speed * step).max(*value);
            }
        }
    }
}

fn initial_gain(sensitivity: Sensitivity) -> f32 {
    match sensitivity {
        Sensitivity::Auto => 0.0,
        Sensitivity::Fixed(gain) => gain,
    }
}

fn unit(value: f32) -> f32 {
    match value.is_nan() {
        true => 0.0,
        false => value.clamp(0.0, 1.0),
    }
}
