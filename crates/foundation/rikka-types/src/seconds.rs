use std::time::Duration;

/// The duration of a number of seconds that came from outside. A negative number or NaN is no
/// time at all, and more than a [`Duration`] holds is its longest.
#[must_use]
pub fn saturating_seconds(seconds: impl Into<f64>) -> Duration {
    let seconds = seconds.into().max(0.0);
    Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
}
