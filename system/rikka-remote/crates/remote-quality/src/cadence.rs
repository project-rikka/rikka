use std::time::Duration;

const SAME_RATE: f64 = 1.05;

/// How often pictures are wanted, against how often the display shows one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    pub interval: Duration,
    pub refresh: Duration,
}

impl Pace {
    fn takes_every_refresh(self) -> bool {
        self.interval <= self.refresh.mul_f64(SAME_RATE)
    }
}

/// Decides when to ask for the next picture so that their average rate is the wanted one.
///
/// The schedule advances by whole intervals from the pictures' own presentation times, so a
/// picture that lands late because the GPU was busy does not put off the ones after it.
#[derive(Debug, Default)]
pub struct Cadence {
    due: Option<Duration>,
}

impl Cadence {
    #[must_use]
    pub fn new() -> Cadence {
        Cadence::default()
    }

    /// Notes a picture the display showed `at`.
    pub fn landed(&mut self, at: Duration, pace: Pace) {
        self.due = Some(match self.due {
            Some(due) if !pace.takes_every_refresh() && at < due + pace.interval => {
                due + pace.interval
            }
            _ => at + pace.interval,
        });
    }

    /// When to ask for the next picture, or `None` to ask at once.
    ///
    /// The request goes out half a refresh early, so that the refresh nearest to the schedule
    /// answers it.
    #[must_use]
    pub fn ask_at(&self, pace: Pace) -> Option<Duration> {
        match pace.takes_every_refresh() {
            true => None,
            false => self.due.map(|due| due.saturating_sub(pace.refresh / 2)),
        }
    }
}
