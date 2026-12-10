use std::time::{Duration, Instant};

use animator_cast::{Clock, Span};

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

#[test]
fn a_span_starts_play_at_its_start_and_ends_or_loops_at_its_stop() {
    let start = Instant::now();
    let mut clock = Clock::default();
    clock.set_length(10.0, start);
    clock.set_span(
        Span {
            start: Some(2.0),
            stop: Some(5.0),
        },
        start,
    );
    clock.seek(8.0, start);
    clock.run(start);
    assert!((clock.time(after(start, 1.0)) - 3.0).abs() < CLOSE);
    assert_eq!(clock.time(after(start, 4.0)), 5.0);
    assert!(clock.has_ended(after(start, 4.0)));

    clock.stop(after(start, 4.0));
    clock.set_repeat(true, after(start, 4.0));
    let restart = after(start, 5.0);
    clock.run(restart);
    assert!((clock.time(after(restart, 4.0)) - 3.0).abs() < CLOSE);
    assert!(!clock.has_ended(after(restart, 40.0)));

    clock.set_span(Span::default(), after(restart, 4.0));
    assert_eq!(clock.lap(), (0.0, 10.0));
}
