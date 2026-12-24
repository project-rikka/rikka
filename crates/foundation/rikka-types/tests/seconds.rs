use std::time::Duration;

use rikka_types::saturating_seconds;

#[test]
fn seconds_from_outside_never_overflow() {
    for (seconds, expected) in [
        (1.5, Duration::from_millis(1500)),
        (-1.0, Duration::ZERO),
        (f64::NAN, Duration::ZERO),
        (f64::NEG_INFINITY, Duration::ZERO),
        (1e300, Duration::MAX),
        (f64::INFINITY, Duration::MAX),
    ] {
        assert_eq!(saturating_seconds(seconds), expected, "{seconds}");
    }
    assert_eq!(saturating_seconds(0.5_f32), Duration::from_millis(500));
}
