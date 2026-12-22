use std::time::{Duration, Instant};

const COARSE_QP: f64 = 34.0;
const FINE_QP: f64 = 28.0;
const SMOOTHING: f64 = 0.1;
const STRAIN: Duration = Duration::from_secs(3);
const PAUSE: Duration = Duration::from_millis(500);
const FIRST_PATIENCE: Duration = Duration::from_secs(10);
const LONGEST_PATIENCE: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Every pixel keeps its own colour.
    Full,
    /// Four pixels share one colour, which leaves more of the bitrate to motion.
    Reduced,
}

/// Chooses how much colour detail the bitrate affords.
///
/// Motion that stays coarse gives colour detail up; it comes back once pictures stayed fine
/// for a while. Each return doubles that while, since every change costs a whole picture.
#[derive(Debug)]
pub struct DetailChooser {
    detail: Detail,
    qp: f64,
    coded_at: Option<Instant>,
    coarse_since: Option<Instant>,
    uneasy_at: Instant,
    patience: Duration,
}

impl DetailChooser {
    #[must_use]
    pub fn new(now: Instant) -> DetailChooser {
        DetailChooser {
            detail: Detail::Full,
            qp: 0.0,
            coded_at: None,
            coarse_since: None,
            uneasy_at: now,
            patience: FIRST_PATIENCE,
        }
    }

    /// Notes the quantizer of a fresh, predicted picture.
    pub fn coded(&mut self, qp: u8, now: Instant) {
        let qp = f64::from(qp);
        let resumed = self
            .coded_at
            .is_none_or(|at| now.saturating_duration_since(at) > PAUSE);
        self.coded_at = Some(now);
        if resumed {
            self.qp = qp;
            self.coarse_since = None;
        } else {
            self.qp += SMOOTHING * (qp - self.qp);
        }
        if self.qp > FINE_QP {
            self.uneasy_at = now;
        }
        if self.qp <= COARSE_QP {
            self.coarse_since = None;
            return;
        }
        let since = *self.coarse_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= STRAIN {
            self.detail = Detail::Reduced;
        }
    }

    pub fn detail(&mut self, now: Instant) -> Detail {
        if self.returns_at().is_some_and(|at| now >= at) {
            self.detail = Detail::Full;
            self.coarse_since = None;
            self.patience = (self.patience * 2).min(LONGEST_PATIENCE);
        }
        self.detail
    }

    /// When colour detail comes back if nothing coarse is coded until then.
    #[must_use]
    pub fn returns_at(&self) -> Option<Instant> {
        (self.detail == Detail::Reduced).then(|| self.uneasy_at + self.patience)
    }
}
