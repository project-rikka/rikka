use std::time::{Duration, Instant};

const ENTER_SHARE: f64 = 0.65;
const LEAVE_SHARE: f64 = 0.8;

#[derive(Debug, Default)]
pub(crate) struct Alr {
    since: Option<Instant>,
    left: Option<Instant>,
}

impl Alr {
    pub(crate) fn leaves(&mut self, sending_bps: f64, target_bps: f64, now: Instant) -> bool {
        match self.since {
            None if sending_bps < ENTER_SHARE * target_bps => {
                self.since = Some(now);
                false
            }
            Some(_) if sending_bps > LEAVE_SHARE * target_bps => {
                self.since = None;
                self.left = Some(now);
                true
            }
            _ => false,
        }
    }

    pub(crate) fn is_limited(&self) -> bool {
        self.since.is_some()
    }

    pub(crate) fn limited_for(&self, now: Instant) -> Duration {
        self.since
            .map_or(Duration::ZERO, |since| now.saturating_duration_since(since))
    }

    pub(crate) fn recently(&self, now: Instant, within: Duration) -> bool {
        self.is_limited()
            || self
                .left
                .is_some_and(|left| now.saturating_duration_since(left) <= within)
    }
}
