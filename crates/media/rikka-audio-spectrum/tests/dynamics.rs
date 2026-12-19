use std::time::Duration;

use rikka_audio_spectrum::{Dynamics, Sensitivity, Tuning};

const STILL: Tuning = Tuning {
    sensitivity: Sensitivity::Fixed(0.0),
    range: 60.0,
    smoothing: 0.0,
    fall: 0.5,
    spread: 0.0,
};

fn frame(fps: u32) -> Duration {
    Duration::from_secs(1) / fps
}

fn run(dynamics: &mut Dynamics, magnitudes: &[f32], seconds: f32, fps: u32) -> Vec<f32> {
    let frames = (seconds * fps as f32).round() as usize;
    for _ in 0..frames {
        dynamics.advance(magnitudes, frame(fps));
    }
    dynamics.values().to_vec()
}

fn decibels(loudness: f32) -> f32 {
    10.0_f32.powf(loudness / 20.0)
}

#[test]
fn fixed_sensitivity_maps_loudness_onto_height() {
    let mut dynamics = Dynamics::new(STILL);
    let values = dynamics
        .advance(&[decibels(-30.0), 1.0, decibels(-80.0), 0.0], frame(60))
        .to_vec();
    let expected = [0.5, 1.0, 0.0, 0.0];
    for (value, expected) in values.iter().zip(expected) {
        assert!((value - expected).abs() < 1e-4, "{values:?}");
    }
}

#[test]
fn falls_alike_at_any_frame_rate() {
    let tuning = Tuning {
        smoothing: 0.4,
        ..STILL
    };
    let fallen = |fps: u32| {
        let mut dynamics = Dynamics::new(tuning);
        run(&mut dynamics, &[1.0], 1.0, fps);
        run(&mut dynamics, &[0.0], 0.25, fps)[0]
    };
    let (slow, fast) = (fallen(30), fallen(240));
    assert!(
        (slow - fast).abs() < 0.05,
        "{slow} at 30 fps, {fast} at 240 fps"
    );
    assert!(slow < 0.95, "{slow}");
}

#[test]
fn a_faster_fall_drops_further() {
    let fallen = |fall: f32| {
        let mut dynamics = Dynamics::new(Tuning { fall, ..STILL });
        run(&mut dynamics, &[1.0], 0.1, 60);
        run(&mut dynamics, &[0.0], 0.2, 60)[0]
    };
    assert!(fallen(0.9) < fallen(0.2) - 0.1);
}

#[test]
fn auto_sensitivity_settles_loud_input_below_the_top() {
    let mut dynamics = Dynamics::new(Tuning {
        sensitivity: Sensitivity::Auto,
        ..STILL
    });
    let value = run(&mut dynamics, &[decibels(12.0)], 4.0, 60)[0];
    assert!((0.85..=1.0).contains(&value), "{value}");
    assert!(dynamics.gain() < -9.0, "{}", dynamics.gain());
}

#[test]
fn auto_sensitivity_lifts_quiet_input() {
    let mut dynamics = Dynamics::new(Tuning {
        sensitivity: Sensitivity::Auto,
        ..STILL
    });
    let quiet = [decibels(-50.0)];
    let first = run(&mut dynamics, &quiet, 0.05, 60)[0];
    let later = run(&mut dynamics, &quiet, 6.0, 60)[0];
    assert!(later > first + 0.2, "{first} then {later}");
}

#[test]
fn silence_leaves_auto_sensitivity_alone() {
    let mut dynamics = Dynamics::new(Tuning {
        sensitivity: Sensitivity::Auto,
        ..STILL
    });
    run(&mut dynamics, &[0.0; 8], 5.0, 60);
    assert_eq!(dynamics.gain(), 0.0);
}

#[test]
fn spread_carries_a_spike_to_its_neighbours() {
    let spike = [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];
    let mut plain = Dynamics::new(STILL);
    assert_eq!(plain.settle(&spike, frame(60)), spike);
    let mut spread = Dynamics::new(Tuning {
        spread: 0.5,
        ..STILL
    });
    let values = spread.settle(&spike, frame(60)).to_vec();
    assert_eq!(values[3], 1.0);
    for offset in 1..=3 {
        assert_eq!(values[3 - offset], values[3 + offset], "{values:?}");
        assert!(values[3 + offset] < values[3 + offset - 1], "{values:?}");
        assert!(values[3 + offset] > 0.0, "{values:?}");
    }
}

#[test]
fn a_held_level_comes_to_a_standstill() {
    let mut dynamics = Dynamics::new(Tuning {
        smoothing: 0.6,
        ..STILL
    });
    dynamics.settle(&[0.7, 0.3], frame(60));
    assert!(!dynamics.is_still());
    for _ in 0..240 {
        dynamics.settle(&[0.7, 0.3], frame(60));
    }
    assert!(dynamics.is_still());
}

#[test]
fn peaks_hold_then_fall_to_rest() {
    let mut dynamics = Dynamics::new(STILL);
    dynamics.settle(&[1.0], frame(60));
    for _ in 0..18 {
        dynamics.settle(&[0.0], frame(60));
    }
    assert_eq!(dynamics.peaks()[0], 1.0);
    assert!(dynamics.values()[0] < 1.0);
    for _ in 0..90 {
        dynamics.settle(&[0.0], frame(60));
    }
    assert!(dynamics.peaks()[0] < 1.0);
    assert!(dynamics.peaks()[0] >= dynamics.values()[0]);
    for _ in 0..600 {
        dynamics.settle(&[0.0], frame(60));
    }
    assert!(dynamics.is_still());
    assert!(dynamics.values()[0] < 1e-3);
}
