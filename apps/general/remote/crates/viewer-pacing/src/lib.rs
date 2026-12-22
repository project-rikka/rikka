//! Decides when the viewer shows a received picture, so that pictures the desktop drew at even
//! intervals are shown at even intervals although the network delivers them unevenly.

mod latch;
mod transit;

use std::time::{Duration, Instant};

pub use latch::Latch;
use transit::Transits;

const RELEASE: f64 = 0.05;

/// Holds each picture just long enough to absorb the jitter measured lately.
///
/// The hold is never longer than one picture interval, and vanishes on a path without jitter.
#[derive(Debug)]
pub struct Smoother {
    transits: Transits,
    hold_us: f64,
    shown: Option<Instant>,
}

impl Smoother {
    #[must_use]
    pub fn new(epoch: Instant) -> Smoother {
        Smoother {
            transits: Transits::new(epoch),
            hold_us: 0.0,
            shown: None,
        }
    }

    /// When to show the picture that arrived `now` and that the desktop showed at `captured_us`
    /// of its clock, among pictures at least `interval` apart.
    pub fn show_at(
        &mut self,
        captured_us: u32,
        now: Instant,
        interval: Duration,
        latch: Option<Latch>,
    ) -> Instant {
        let captured = self.transits.observe(captured_us, now);
        let wanted = self.transits.jitter_us().min(interval.as_micros() as f64);
        self.hold_us = match wanted >= self.hold_us {
            true => wanted,
            false => self.hold_us + RELEASE * (wanted - self.hold_us),
        };
        let even = self
            .transits
            .expected(captured)
            .checked_add(Duration::from_secs_f64(self.hold_us / 1e6))
            .unwrap_or(now);
        let settled = latch.map_or(even, |latch| latch.keep_clear(even, interval));
        let at = settled
            .max(now)
            .max(self.shown.unwrap_or(now))
            .min(now + interval);
        self.shown = Some(at);
        at
    }

    /// How long pictures are held at the moment.
    #[must_use]
    pub fn hold(&self) -> Duration {
        Duration::from_secs_f64(self.hold_us / 1e6)
    }
}
