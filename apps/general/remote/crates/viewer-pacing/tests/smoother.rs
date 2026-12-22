use std::time::{Duration, Instant};

use viewer_pacing::{Latch, Smoother};

const INTERVAL: Duration = Duration::from_micros(16_667);
const PATH: Duration = Duration::from_millis(9);
const FAR_CLOCK: u32 = u32::MAX - 3_000_000;

struct Shown {
    arrived: Instant,
    at: Instant,
}

fn play(pictures: u32, late: impl Fn(u32) -> Duration, latch: Option<Latch>) -> Vec<Shown> {
    let start = Instant::now();
    let mut smoother = Smoother::new(start);
    let mut arrived = start;
    (0..pictures)
        .map(|index| {
            let captured = INTERVAL * index;
            arrived = arrived.max(start + captured + PATH + late(index));
            let captured_us = FAR_CLOCK.wrapping_add(captured.as_micros() as u32);
            let at = smoother.show_at(captured_us, arrived, INTERVAL, latch);
            Shown { arrived, at }
        })
        .collect()
}

fn unevenness(times: impl Iterator<Item = Instant>) -> f64 {
    let times: Vec<Instant> = times.collect();
    let deviations: Vec<f64> = times
        .windows(2)
        .map(|pair| {
            (pair[1].duration_since(pair[0]).as_secs_f64() - INTERVAL.as_secs_f64()).abs() * 1e3
        })
        .collect();
    deviations.iter().sum::<f64>() / deviations.len() as f64
}

fn jitter(index: u32) -> Duration {
    Duration::from_micros(u64::from(index.wrapping_mul(2_654_435_761) >> 16) % 6000)
}

#[test]
fn a_steady_path_adds_no_delay() {
    for shown in play(600, |_| Duration::ZERO, None) {
        assert!(shown.at.duration_since(shown.arrived) <= Duration::from_micros(50));
    }
}

#[test]
fn jitter_is_evened_out_at_a_bounded_cost() {
    let shown = play(1200, jitter, None);
    let settled = &shown[200..];
    let before = unevenness(settled.iter().map(|shown| shown.arrived));
    let after = unevenness(settled.iter().map(|shown| shown.at));
    assert!(
        after < before / 5.0,
        "{after} ms of unevenness left of {before} ms"
    );
    for shown in &shown {
        assert!(shown.at >= shown.arrived);
        assert!(shown.at.duration_since(shown.arrived) <= INTERVAL);
    }
}

#[test]
fn a_rare_spike_does_not_slow_the_pictures_around_it() {
    let spike = |index| match index % 100 {
        50 => Duration::from_millis(12),
        _ => Duration::ZERO,
    };
    for (index, shown) in play(1000, spike, None).iter().enumerate().skip(100) {
        if index % 100 != 50 && index % 100 != 51 {
            assert!(
                shown.at.duration_since(shown.arrived) <= Duration::from_millis(1),
                "picture {index} waited"
            );
        }
    }
}

#[test]
fn pictures_stay_clear_of_the_moment_the_display_takes_one() {
    let start = Instant::now();
    for phase in 0..17 {
        let latch = Latch {
            at: start + Duration::from_secs(1) + Duration::from_millis(phase),
            period: INTERVAL,
        };
        let flutter = |index| match index % 40 {
            20 => Duration::from_micros(800),
            _ => Duration::ZERO,
        };
        let taken: Vec<u128> = play(400, flutter, Some(latch))
            .iter()
            .skip(100)
            .map(|shown| {
                let ready = shown.at + Duration::from_micros(2500);
                (ready + INTERVAL * 600).duration_since(latch.at).as_nanos() / INTERVAL.as_nanos()
            })
            .collect();
        let steady = taken.windows(2).all(|pair| pair[1] - pair[0] == 1);
        assert!(steady, "a picture was skipped or repeated at phase {phase}");
    }
}
