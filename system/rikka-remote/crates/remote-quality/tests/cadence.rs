use std::time::Duration;

use remote_quality::{Cadence, Pace};

fn hertz(rate: f64) -> Duration {
    Duration::from_secs_f64(1.0 / rate)
}

fn taken(display: f64, wanted: f64, seconds: f64) -> Vec<Duration> {
    let pace = Pace {
        interval: hertz(wanted),
        refresh: hertz(display),
    };
    let mut cadence = Cadence::new();
    let mut taken = Vec::new();
    let refreshes = (display * seconds) as u32;
    for refresh in 0..refreshes {
        let at = pace.refresh * refresh;
        if cadence.ask_at(pace).is_none_or(|ask| at >= ask) {
            cadence.landed(at, pace);
            taken.push(at);
        }
    }
    taken
}

#[test]
fn a_faster_display_is_thinned_to_the_wanted_rate_and_never_below() {
    for (display, wanted) in [
        (144.0, 60.0),
        (165.0, 60.0),
        (180.0, 144.0),
        (120.0, 60.0),
        (240.0, 100.0),
    ] {
        let pictures = taken(display, wanted, 10.0);
        let rate = pictures.len() as f64 / 10.0;
        assert!(
            (rate - wanted).abs() <= 0.5,
            "{display} Hz gave {rate} pictures a second instead of {wanted}"
        );
        let longest = pictures
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .max()
            .unwrap();
        assert!(
            longest <= hertz(wanted) + hertz(display),
            "{display} Hz left a gap of {longest:?}"
        );
    }
}

#[test]
fn a_display_at_about_the_wanted_rate_gives_every_picture() {
    for (display, wanted) in [(60.0, 60.0), (59.94, 60.0), (61.0, 60.0), (60.0, 144.0)] {
        assert_eq!(
            taken(display, wanted, 5.0).len(),
            (display * 5.0) as usize,
            "{display} Hz"
        );
    }
}

#[test]
fn a_rate_that_drops_after_hours_of_every_refresh_takes_effect_at_once() {
    let refresh = hertz(62.0);
    let every = Pace {
        interval: hertz(60.0),
        refresh,
    };
    let slower = Pace {
        interval: hertz(30.0),
        refresh,
    };
    let mut cadence = Cadence::new();
    let mut at = Duration::ZERO;
    for _ in 0..62 * 3600 {
        cadence.landed(at, every);
        at += refresh;
    }
    assert!(
        cadence
            .ask_at(slower)
            .is_some_and(|ask| ask <= at + slower.interval)
    );
}

#[test]
fn a_picture_after_a_rest_starts_a_new_schedule() {
    let pace = Pace {
        interval: hertz(60.0),
        refresh: hertz(144.0),
    };
    let mut cadence = Cadence::new();
    cadence.landed(Duration::from_secs(1), pace);
    let later = Duration::from_secs(9);
    assert!(cadence.ask_at(pace).is_some_and(|ask| ask < later));
    cadence.landed(later, pace);
    assert!(cadence.ask_at(pace).is_some_and(|ask| ask > later));
}
