use std::time::Duration;

use rikka_audio_spectrum::{Frame, Scope, Sensitivity, Signal};

use crate::{RATE, both, tone};

const SPAN: Duration = Duration::from_millis(20);
const POINTS: usize = 64;
const HEARD: usize = 4_000;

fn traced(frames: &[Frame], sensitivity: Sensitivity, signal: Signal) -> (Vec<f32>, bool) {
    let mut scope = Scope::new(RATE, SPAN);
    scope.hear(frames);
    let sweep = scope.sweep(sensitivity, Duration::from_millis(16));
    let mut points = vec![1.0; POINTS];
    sweep.trace(signal, &mut points);
    (points, sweep.is_silent())
}

#[test]
fn the_trigger_holds_a_steady_tone_in_place() {
    let (early, _) = traced(
        &both(tone(440.0, 0.5, 0.0, HEARD)),
        Sensitivity::Fixed(0.0),
        Signal::Mix,
    );
    let (late, _) = traced(
        &both(tone(440.0, 0.5, 1.3, HEARD)),
        Sensitivity::Fixed(0.0),
        Signal::Mix,
    );
    for (early, late) in early.iter().zip(&late) {
        assert!((early - late).abs() < 0.05, "{early:?} against {late:?}");
    }
}

#[test]
fn a_sweep_starts_on_a_rising_zero_crossing() {
    let (points, _) = traced(
        &both(tone(440.0, 0.5, 0.7, HEARD)),
        Sensitivity::Fixed(0.0),
        Signal::Mix,
    );
    assert!(points[0].abs() < 0.02, "{points:?}");
    assert!(points[1] > points[0], "{points:?}");
}

#[test]
fn auto_sensitivity_fills_the_height() {
    let (points, _) = traced(
        &both(tone(440.0, 0.05, 0.0, HEARD)),
        Sensitivity::Auto,
        Signal::Mix,
    );
    let tallest = points.iter().map(|point| point.abs()).fold(0.0, f32::max);
    assert!((0.75..=0.91).contains(&tallest), "{tallest}");
}

#[test]
fn silence_draws_a_flat_line() {
    let (points, silent) = traced(&[[0.0; 2]; HEARD], Sensitivity::Auto, Signal::Mix);
    assert!(silent);
    assert!(points.iter().all(|point| *point == 0.0));
}

#[test]
fn signals_pick_their_channel() {
    let frames: Vec<Frame> = tone(440.0, 0.5, 0.0, HEARD)
        .map(|left| [left, 0.0])
        .collect();
    let (left, _) = traced(&frames, Sensitivity::Fixed(0.0), Signal::Left);
    let (right, _) = traced(&frames, Sensitivity::Fixed(0.0), Signal::Right);
    assert!(left.iter().any(|point| point.abs() > 0.4));
    assert!(right.iter().all(|point| *point == 0.0));
}
