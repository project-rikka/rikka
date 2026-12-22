use std::time::{Duration, Instant};

const DEPTH: Duration = Duration::from_millis(100);
const DEBT: Duration = Duration::from_millis(200);

/// What the path takes: `average` over time and `peak` while a single picture is sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rates {
    pub average_bps: u64,
    pub peak_bps: u64,
}

#[derive(Debug)]
pub(crate) struct Budget {
    bytes_per_second: f64,
    peak_bytes_per_second: f64,
    tokens: f64,
    updated: Instant,
}

impl Budget {
    pub(crate) fn new(rates: Rates, now: Instant) -> Budget {
        let bytes_per_second = rates.average_bps as f64 / 8.0;
        Budget {
            bytes_per_second,
            peak_bytes_per_second: rates.peak_bps as f64 / 8.0,
            tokens: bytes_per_second * DEPTH.as_secs_f64(),
            updated: now,
        }
    }

    pub(crate) fn set_rates(&mut self, rates: Rates, now: Instant) {
        self.refill(now);
        self.bytes_per_second = rates.average_bps as f64 / 8.0;
        self.peak_bytes_per_second = rates.peak_bps as f64 / 8.0;
        self.tokens = self.tokens.min(self.over(DEPTH));
    }

    pub(crate) fn over(&self, span: Duration) -> f64 {
        self.bytes_per_second * span.as_secs_f64()
    }

    pub(crate) fn deliverable(&self, span: Duration) -> f64 {
        self.peak_bytes_per_second * span.as_secs_f64()
    }

    pub(crate) fn tokens(&mut self, now: Instant) -> f64 {
        self.refill(now);
        self.tokens
    }

    pub(crate) fn spend(&mut self, bytes: usize, now: Instant) {
        self.refill(now);
        self.tokens = (self.tokens - bytes as f64).max(-self.over(DEBT));
    }

    pub(crate) fn until(&mut self, wanted: f64, now: Instant) -> Option<Duration> {
        if wanted > self.over(DEPTH) || self.bytes_per_second <= 0.0 {
            return None;
        }
        let missing = (wanted - self.tokens(now)).max(0.0);
        Some(Duration::from_secs_f64(missing / self.bytes_per_second))
    }

    fn refill(&mut self, now: Instant) {
        let elapsed = now.saturating_duration_since(self.updated);
        self.updated = self.updated.max(now);
        self.tokens = (self.tokens + self.over(elapsed)).min(self.over(DEPTH));
    }
}
