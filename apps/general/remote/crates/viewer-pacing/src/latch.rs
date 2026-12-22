use std::time::{Duration, Instant};

const DRAWING: Duration = Duration::from_micros(2500);
const GUARD: Duration = Duration::from_millis(1);
const WHOLE: f64 = 0.02;

/// When the viewer's display takes a frame: once `at`, and once every `period` from then on.
///
/// Pictures that come at the display's own pace but right at such a moment would fall before it
/// one time and behind it the next, so that one is shown twice and another never. The smoother
/// moves them behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Latch {
    pub at: Instant,
    pub period: Duration,
}

impl Latch {
    pub(crate) fn keep_clear(self, shown: Instant, interval: Duration) -> Instant {
        let period = self.period.as_secs_f64();
        if period <= 0.0 || !divides(interval.as_secs_f64(), period) {
            return shown;
        }
        let ready = shown + DRAWING + GUARD;
        let since = match ready.checked_duration_since(self.at) {
            Some(after) => after.as_secs_f64() % period,
            None => {
                let before = self.at.saturating_duration_since(ready).as_secs_f64() % period;
                (period - before) % period
            }
        };
        let clear = (GUARD * 2).as_secs_f64();
        match since < clear {
            true => shown + Duration::from_secs_f64(clear - since),
            false => shown,
        }
    }
}

fn divides(interval: f64, period: f64) -> bool {
    let ratio = interval / period;
    let whole = ratio.round();
    whole >= 1.0 && (ratio - whole).abs() <= WHOLE * whole
}
