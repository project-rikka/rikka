use std::collections::BTreeSet;

use animator_sound::{Arrangement, ClipId, SoundSetting};
use rikka_model::mmd::FRAMES_PER_SECOND;

pub(crate) const SNAP_REACH: f32 = 8.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Snap {
    targets: Vec<f64>,
    reach: f64,
    on: bool,
}

impl Snap {
    #[must_use]
    pub fn off() -> Self {
        Self {
            targets: Vec::new(),
            reach: 0.0,
            on: false,
        }
    }

    #[must_use]
    pub fn new(targets: impl IntoIterator<Item = f64>, reach: f64) -> Self {
        let mut targets: Vec<f64> = targets
            .into_iter()
            .filter(|time| time.is_finite())
            .collect();
        targets.sort_by(f64::total_cmp);
        targets.dedup();
        Self {
            targets,
            reach,
            on: true,
        }
    }

    #[must_use]
    pub fn around(
        arrangement: &Arrangement,
        playhead: f64,
        moving: &BTreeSet<ClipId>,
        reach: f64,
    ) -> Self {
        let edges = arrangement.tracks().iter().flat_map(|track| {
            track
                .clips()
                .iter()
                .filter(|clip| !moving.contains(&clip.id()))
                .flat_map(|clip| [clip.start(), clip.end()])
        });
        let keys = arrangement.tracks().iter().flat_map(|track| {
            track
                .automation()
                .tracks()
                .keys(&SoundSetting::Volume)
                .iter()
                .map(|key| f64::from(key.frame) / f64::from(FRAMES_PER_SECOND))
        });
        Self::new(edges.chain(keys).chain([0.0, playhead]), reach)
    }

    #[must_use]
    pub fn is_on(&self) -> bool {
        self.on
    }

    fn nearest(&self, time: f64) -> Option<f64> {
        let after = self.targets.partition_point(|target| *target < time);
        [after.checked_sub(1), Some(after)]
            .into_iter()
            .flatten()
            .filter_map(|at| self.targets.get(at).copied())
            .filter(|target| (target - time).abs() <= self.reach)
            .min_by(|one, two| (one - time).abs().total_cmp(&(two - time).abs()))
    }

    #[must_use]
    pub fn pull(&self, time: f64) -> f64 {
        if !self.on {
            return time;
        }
        self.nearest(time).unwrap_or_else(|| on_frame(time))
    }

    #[must_use]
    pub fn pull_span(&self, start: f64, length: f64) -> f64 {
        if !self.on {
            return start;
        }
        let by_start = self.nearest(start).map(|target| target - start);
        let by_end = self
            .nearest(start + length)
            .map(|target| target - start - length);
        let shift = match (by_start, by_end) {
            (Some(one), Some(two)) if two.abs() < one.abs() => Some(two),
            (Some(one), _) => Some(one),
            (None, two) => two,
        };
        match shift {
            Some(shift) => start + shift,
            None => on_frame(start),
        }
    }
}

#[must_use]
pub fn on_frame(time: f64) -> f64 {
    let rate = f64::from(FRAMES_PER_SECOND);
    (time * rate).round() / rate
}
