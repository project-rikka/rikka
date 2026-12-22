use std::time::{Duration, Instant};

const NEAR_CEILING: f64 = 0.9;
const SHARE_PROVEN: f64 = 1.1;
const STEP: f64 = 2.0;
const SHORTEST_REST: Duration = Duration::from_secs(5);
const LONGEST_REST: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub(crate) struct Headroom {
    ceiling: f64,
    proven: f64,
    best: f64,
    rest: Duration,
    failed: Option<Instant>,
}

impl Default for Headroom {
    fn default() -> Headroom {
        Headroom {
            ceiling: 0.0,
            proven: 0.0,
            best: 0.0,
            rest: SHORTEST_REST,
            failed: None,
        }
    }
}

impl Headroom {
    pub(crate) fn set_ceiling(&mut self, ceiling: f64) {
        self.ceiling = ceiling;
        self.proven = self.proven.min(ceiling);
    }

    pub(crate) fn ceiling(&self) -> f64 {
        self.ceiling
    }

    pub(crate) fn proven(&self) -> f64 {
        self.proven
    }

    pub(crate) fn wants(&self, target: f64, now: Instant) -> Option<f64> {
        let known = self.proven.max(target);
        let rested = self
            .failed
            .is_none_or(|failed| now.saturating_duration_since(failed) >= self.rest);
        (rested && known < NEAR_CEILING * self.ceiling).then_some(STEP * known)
    }

    pub(crate) fn probed(&mut self, estimate: f64, now: Instant) {
        self.proven = self.proven.max(estimate.min(self.ceiling));
        if estimate >= SHARE_PROVEN * self.best {
            self.best = estimate;
            self.rest = SHORTEST_REST;
            self.failed = None;
        } else {
            self.fail(now);
        }
    }

    pub(crate) fn congested(&mut self, now: Instant) {
        self.proven = 0.0;
        self.failed = Some(now);
    }

    pub(crate) fn fail(&mut self, now: Instant) {
        if self.failed.is_some() {
            self.rest = (self.rest * 2).min(LONGEST_REST);
        }
        self.failed = Some(now);
    }
}
