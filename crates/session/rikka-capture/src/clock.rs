use std::time::Duration;

use rustix::time::{ClockId, clock_gettime};

/// The time on the clock that [`Captured::Ready`](crate::Captured::Ready) names presentations on.
#[must_use]
pub fn presentation_clock() -> Duration {
    let now = clock_gettime(ClockId::Monotonic);
    Duration::new(now.tv_sec.unsigned_abs(), now.tv_nsec as u32)
}
