use glam::Vec3;
use rikka_spatial_audio::{Hrtf, Input, Panning, SpatialPlacement, SpatialVoice};

use crate::synthetic::{self, RATE, TAPS, arrival, ears, energy, impulse, largest_step, render};

fn placed(position: Vec3) -> SpatialPlacement {
    SpatialPlacement {
        position,
        ..SpatialPlacement::default()
    }
}

#[test]
fn source_at_the_right_is_louder_and_earlier_in_the_right_ear() {
    let hrtf = synthetic::hrtf();
    let mut voice = SpatialVoice::new(Some(hrtf));
    let output = render(
        &mut voice,
        &impulse(256),
        &placed(Vec3::new(2.0, 0.3, -0.5)),
    );
    let [left, right] = ears(&output);
    assert!(energy(&right) > 2.0 * energy(&left));
    assert!(arrival(&right) < arrival(&left));
}

#[test]
fn impulse_at_a_measured_direction_reproduces_its_responses() {
    let set = synthetic::head();
    let hrtf = Hrtf::new(&set, RATE).expect("48 kHz is supported");
    for measurement in set.measurements() {
        let mut voice = SpatialVoice::new(Some(hrtf.clone()));
        let inside_reference = measurement.direction * 0.5;
        let output = render(&mut voice, &impulse(2 * TAPS), &placed(inside_reference));
        for (ear, response) in ears(&output)
            .iter()
            .zip([&measurement.left, &measurement.right])
        {
            assert_eq!(
                &ear[..TAPS],
                &response.taps[..],
                "at {}",
                measurement.direction
            );
            assert!(ear[TAPS..].iter().all(|&sample| sample == 0.0));
        }
    }
}

#[test]
fn moving_source_glides_without_clicks() {
    let mut voice = SpatialVoice::new(Some(synthetic::hrtf()));
    let block = 64;
    let frequency = 440.0;
    let mut output = Vec::new();
    for index in 0..RATE as usize / block {
        let time = (index * block) as f32 / RATE as f32;
        let angle = time * std::f32::consts::TAU * 3.0;
        let position = Vec3::new(angle.sin(), 0.4 * (time * 5.0).sin(), -angle.cos()) * 1.5;
        let input: Vec<f32> = (0..block)
            .map(|offset| {
                let t = (index * block + offset) as f32 / RATE as f32;
                0.5 * (t * std::f32::consts::TAU * frequency).sin()
            })
            .collect();
        output.extend(render(&mut voice, &input, &placed(position)));
    }
    let largest_filter_gain = 0.9 * (1.0 + 0.2 + 0.05);
    let smooth = 0.5 * std::f32::consts::TAU * frequency / RATE as f32 * largest_filter_gain;
    for ear in ears(&output) {
        let step = largest_step(&ear[TAPS..]);
        assert!(step < 1.5 * smooth, "step {step} exceeds {smooth}");
    }
}

#[test]
fn switching_panning_crossfades() {
    let mut voice = SpatialVoice::new(Some(synthetic::hrtf()));
    let frequency = 300.0;
    let mut output = Vec::new();
    for index in 0..40 {
        let panning = if index / 10 % 2 == 0 {
            Panning::Hrtf
        } else {
            Panning::EqualPower
        };
        let input: Vec<f32> = (0..100)
            .map(|offset| {
                let t = (index * 100 + offset) as f32 / RATE as f32;
                0.5 * (t * std::f32::consts::TAU * frequency).sin()
            })
            .collect();
        let placement = SpatialPlacement {
            panning,
            ..placed(Vec3::new(0.7, 0.0, -0.7))
        };
        output.extend(render(&mut voice, &input, &placement));
    }
    let smooth = 0.5 * std::f32::consts::TAU * frequency / RATE as f32;
    for ear in ears(&output) {
        let step = largest_step(&ear[TAPS..]);
        assert!(step < 2.0 * smooth, "step {step} exceeds {smooth}");
    }
}

#[test]
fn distance_attenuates_the_binaural_output() {
    let hrtf = synthetic::hrtf();
    let direction = Vec3::new(0.3, 0.2, -1.0).normalize();
    let near = render(
        &mut SpatialVoice::new(Some(hrtf.clone())),
        &impulse(128),
        &placed(direction),
    );
    let far = render(
        &mut SpatialVoice::new(Some(hrtf)),
        &impulse(128),
        &placed(direction * 4.0),
    );
    for (near, far) in near.iter().zip(&far) {
        assert!((near * 0.25 - far).abs() < 1e-6);
    }
}

#[test]
fn stereo_input_is_downmixed_to_mono() {
    let placement = placed(Vec3::new(-1.0, 0.5, 0.2));
    let mono = synthetic::noise(300);
    let doubled: Vec<f32> = mono.iter().flat_map(|&sample| [sample, sample]).collect();
    let opposed: Vec<f32> = mono.iter().flat_map(|&sample| [sample, -sample]).collect();
    let expected = render(
        &mut SpatialVoice::new(Some(synthetic::hrtf())),
        &mono,
        &placement,
    );
    let mut same = vec![0.0; 600];
    SpatialVoice::new(Some(synthetic::hrtf())).mix(Input::Stereo(&doubled), &mut same, &placement);
    assert_eq!(same, expected);
    let mut cancelled = vec![0.0; 600];
    SpatialVoice::new(Some(synthetic::hrtf())).mix(
        Input::Stereo(&opposed),
        &mut cancelled,
        &placement,
    );
    assert!(cancelled.iter().all(|&sample| sample == 0.0));
}

#[test]
fn rate_conversion_keeps_interaural_cues_and_level() {
    let set = synthetic::head();
    let resampled = Hrtf::new(&set, 96_000).expect("96 kHz is supported");
    assert!(resampled.taps() >= 2 * TAPS);
    let position = Vec3::new(1.0, 0.0, -0.2);
    let native = render(
        &mut SpatialVoice::new(Some(synthetic::hrtf())),
        &impulse(256),
        &placed(position),
    );
    let doubled = render(
        &mut SpatialVoice::new(Some(resampled)),
        &impulse(512),
        &placed(position),
    );
    let [native_left, native_right] = ears(&native);
    let [left, right] = ears(&doubled);
    let native_lead = arrival(&native_left) as f32 - arrival(&native_right) as f32;
    let lead = arrival(&left) as f32 - arrival(&right) as f32;
    assert!(
        (lead - 2.0 * native_lead).abs() <= 2.0,
        "lead {lead} against {native_lead}"
    );
    for (resampled, native) in [(&left, &native_left), (&right, &native_right)] {
        let gain: f32 = resampled.iter().sum();
        let expected: f32 = native.iter().sum();
        assert!(
            (gain / expected - 1.0).abs() < 0.05,
            "gain {gain} against {expected}"
        );
    }
}
