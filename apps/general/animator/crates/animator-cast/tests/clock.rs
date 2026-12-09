use std::time::{Duration, Instant};

use animator_cast::Clock;

const CLOSE: f32 = 1e-3;

fn after(start: Instant, seconds: f32) -> Instant {
    start + Duration::from_secs_f32(seconds)
}

#[test]
fn clock_stops_at_the_end_unless_it_repeats() {
    let start = Instant::now();
    let mut clock = Clock::default();
    clock.run(start);
    assert!(!clock.is_running(), "an empty timeline does not run");

    clock.set_length(10.0, start);
    clock.run(start);
    assert!((clock.time(after(start, 4.0)) - 4.0).abs() < CLOSE);
    assert_eq!(clock.time(after(start, 12.0)), 10.0);
    assert!(clock.has_ended(after(start, 12.0)));

    clock.set_repeat(true, after(start, 1.0));
    assert!((clock.time(after(start, 12.0)) - 2.0).abs() < CLOSE);
    assert!(!clock.has_ended(after(start, 30.0)));
}
