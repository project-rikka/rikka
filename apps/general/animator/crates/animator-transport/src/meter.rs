use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use animator_sound::TrackId;

use crate::mixer::{MIX_RATE, Mixer};

const METERED: usize = 64;
const FREE: u32 = u32::MAX;
const FALL_DB_PER_SECOND: f32 = 24.0;

#[derive(Clone, Debug)]
pub struct Meter {
    bank: Arc<MeterBank>,
    track: Option<TrackId>,
}

impl Meter {
    pub(crate) fn track(bank: &Arc<MeterBank>, track: TrackId) -> Self {
        Self {
            bank: Arc::clone(bank),
            track: Some(track),
        }
    }

    pub(crate) fn master(bank: &Arc<MeterBank>) -> Self {
        Self {
            bank: Arc::clone(bank),
            track: None,
        }
    }

    #[must_use]
    pub fn level(&self) -> f32 {
        match self.track {
            Some(track) => self.bank.level(track),
            None => f32::from_bits(self.bank.master.load(Ordering::Relaxed)),
        }
    }
}

#[derive(Debug)]
pub(crate) struct MeterBank {
    tracks: [AtomicU32; METERED],
    levels: [AtomicU32; METERED],
    master: AtomicU32,
}

impl Default for MeterBank {
    fn default() -> Self {
        Self {
            tracks: std::array::from_fn(|_| AtomicU32::new(FREE)),
            levels: std::array::from_fn(|_| AtomicU32::new(0)),
            master: AtomicU32::new(0),
        }
    }
}

impl MeterBank {
    fn level(&self, track: TrackId) -> f32 {
        self.tracks
            .iter()
            .position(|held| held.load(Ordering::Relaxed) == track.number())
            .map_or(0.0, |slot| {
                f32::from_bits(self.levels[slot].load(Ordering::Relaxed))
            })
    }

    pub(crate) fn publish(&self, mixer: &Mixer, frames: usize) {
        let fall = 10f32.powf(-FALL_DB_PER_SECOND * frames as f32 / MIX_RATE as f32 / 20.0);
        let mut used = 0;
        for ((track, peak), (slot, level)) in
            mixer.peaks().zip(self.tracks.iter().zip(&self.levels))
        {
            let held = match slot.swap(track.number(), Ordering::Relaxed) == track.number() {
                true => f32::from_bits(level.load(Ordering::Relaxed)),
                false => 0.0,
            };
            level.store(peak.max(held * fall).to_bits(), Ordering::Relaxed);
            used += 1;
        }
        for slot in &self.tracks[used.min(METERED)..] {
            slot.store(FREE, Ordering::Relaxed);
        }
        let held = f32::from_bits(self.master.load(Ordering::Relaxed));
        self.master.store(
            mixer.master_peak().max(held * fall).to_bits(),
            Ordering::Relaxed,
        );
    }

    pub(crate) fn silence(&self) {
        for level in &self.levels {
            level.store(0, Ordering::Relaxed);
        }
        self.master.store(0, Ordering::Relaxed);
    }
}
