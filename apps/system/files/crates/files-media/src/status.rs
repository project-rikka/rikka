use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rikka_types::saturating_seconds;
use rikka_worker::{Observable, Stop};

use crate::error::Error;

const PUBLISH_INTERVAL: Duration = Duration::from_millis(100);
const RATE_SAMPLE: Duration = Duration::from_millis(500);
const RATE_SMOOTHING: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Preparing,
    Formatting,
    Writing,
    Syncing,
    Verifying,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Finished,
    Cancelled,
    Failed(Error),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub phase: Phase,
    pub done: u64,
    pub total: Option<u64>,
    pub rate: Option<f64>,
    pub outcome: Option<Outcome>,
}

impl Status {
    pub(crate) fn starting() -> Status {
        Status {
            phase: Phase::Preparing,
            done: 0,
            total: None,
            rate: None,
            outcome: None,
        }
    }

    #[must_use]
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total.filter(|total| *total > 0)?;
        Some((self.done as f64 / total as f64).clamp(0.0, 1.0))
    }

    #[must_use]
    pub fn remaining(&self) -> Option<Duration> {
        let total = self.total?;
        let rate = self.rate.filter(|rate| *rate > 0.0)?;
        Some(saturating_seconds(
            total.saturating_sub(self.done) as f64 / rate,
        ))
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Stop for Cancel {
    fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }
}

pub(crate) struct Reporter {
    status: Observable<Status>,
    cancel: Cancel,
    phase: Phase,
    total: Option<u64>,
    meter: Meter,
    published: Option<Instant>,
}

impl Reporter {
    pub(crate) fn new(status: Observable<Status>, cancel: Cancel) -> Reporter {
        Reporter {
            status,
            cancel,
            phase: Phase::Preparing,
            total: None,
            meter: Meter::default(),
            published: None,
        }
    }

    pub(crate) fn phase(&mut self, phase: Phase, total: Option<u64>) {
        self.phase = phase;
        self.total = total;
        self.meter = Meter::default();
        self.published = Some(Instant::now());
        self.status.set(Status {
            phase,
            done: 0,
            total,
            rate: None,
            outcome: None,
        });
    }

    pub(crate) fn advance(&mut self, done: u64) {
        let now = Instant::now();
        let rate = self.meter.record(now, done);
        let due = self
            .published
            .is_none_or(|published| now.duration_since(published) >= PUBLISH_INTERVAL);
        if !due && Some(done) != self.total {
            return;
        }
        self.published = Some(now);
        self.status.set(Status {
            phase: self.phase,
            done,
            total: self.total,
            rate,
            outcome: None,
        });
    }

    pub(crate) fn check(&self) -> Result<(), Error> {
        if self.cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn finish(&mut self, result: Result<(), Error>) {
        let outcome = match result {
            Ok(()) => Outcome::Finished,
            Err(Error::Cancelled) => Outcome::Cancelled,
            Err(error) => Outcome::Failed(error),
        };
        self.status.modify(|status| {
            status.rate = None;
            status.outcome = Some(outcome);
            true
        });
    }
}

#[derive(Debug, Default)]
struct Meter {
    last: Option<(Instant, u64)>,
    rate: Option<f64>,
}

impl Meter {
    fn record(&mut self, now: Instant, done: u64) -> Option<f64> {
        let Some((at, before)) = self.last else {
            self.last = Some((now, done));
            return None;
        };
        let elapsed = now.duration_since(at);
        if elapsed < RATE_SAMPLE {
            return self.rate;
        }
        let instant = done.saturating_sub(before) as f64 / elapsed.as_secs_f64();
        self.rate = Some(match self.rate {
            None => instant,
            Some(rate) => rate + (instant - rate) * RATE_SMOOTHING,
        });
        self.last = Some((now, done));
        self.rate
    }
}
