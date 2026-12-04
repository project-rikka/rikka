use rikka_spatial_audio::{Attenuation, DistanceModel, Error};

const TOLERANCE: f32 = 1e-6;

#[test]
fn distance_models_follow_web_audio() {
    use DistanceModel::{Exponential, Inverse, Linear};
    let cases = [
        (Inverse, 1.0, 10_000.0, 1.0, 0.5, 1.0),
        (Inverse, 1.0, 10_000.0, 1.0, 1.0, 1.0),
        (Inverse, 1.0, 10_000.0, 1.0, 2.0, 0.5),
        (Inverse, 1.0, 10_000.0, 1.0, 10.0, 0.1),
        (Inverse, 2.0, 10_000.0, 0.5, 6.0, 0.5),
        (Inverse, 1.0, 10_000.0, 0.0, 50.0, 1.0),
        (Inverse, 0.0, 10_000.0, 1.0, 3.0, 0.0),
        (Inverse, 1.0, 4.0, 1.0, 100.0, 0.25),
        (Linear, 1.0, 11.0, 1.0, 0.0, 1.0),
        (Linear, 1.0, 11.0, 1.0, 6.0, 0.5),
        (Linear, 1.0, 11.0, 1.0, 11.0, 0.0),
        (Linear, 1.0, 11.0, 1.0, 20.0, 0.0),
        (Linear, 1.0, 11.0, 0.5, 6.0, 0.75),
        (Linear, 1.0, 11.0, 2.0, 6.0, 0.5),
        (Linear, 5.0, 5.0, 0.25, 9.0, 0.75),
        (Linear, 1.0, f32::INFINITY, 1.0, 1e9, 1.0),
        (Exponential, 1.0, 10_000.0, 1.0, 4.0, 0.25),
        (Exponential, 1.0, 10_000.0, 2.0, 3.0, 1.0 / 9.0),
        (Exponential, 2.0, 10_000.0, 0.5, 8.0, 0.5),
        (Exponential, 2.0, 10_000.0, 0.5, 1.0, 1.0),
        (Exponential, 0.0, 10_000.0, 1.0, 3.0, 0.0),
        (Exponential, 1.0, 16.0, 0.5, 100.0, 0.25),
    ];
    for (model, reference, maximum, rolloff, distance, expected) in cases {
        let attenuation = Attenuation::new(model, reference, maximum, rolloff).expect("valid");
        let gain = attenuation.gain(distance);
        assert!(
            (gain - expected).abs() <= TOLERANCE,
            "{model:?} ref {reference} max {maximum} rolloff {rolloff} at {distance}: {gain} != {expected}"
        );
    }
}

#[test]
fn default_attenuation_is_web_audio_default() {
    let attenuation = Attenuation::default();
    assert_eq!(attenuation.model(), DistanceModel::Inverse);
    assert_eq!(attenuation.reference_distance(), 1.0);
    assert_eq!(attenuation.maximum_distance(), 10_000.0);
    assert_eq!(attenuation.rolloff(), 1.0);
}

#[test]
fn invalid_attenuation_is_refused() {
    let cases = [
        (-1.0, 10.0, 1.0),
        (f32::NAN, 10.0, 1.0),
        (2.0, 1.0, 1.0),
        (0.0, 0.0, 1.0),
        (1.0, f32::NAN, 1.0),
        (1.0, 10.0, -0.5),
        (1.0, 10.0, f32::INFINITY),
    ];
    for (reference, maximum, rolloff) in cases {
        let result = Attenuation::new(DistanceModel::Inverse, reference, maximum, rolloff);
        assert!(
            matches!(result, Err(Error::Attenuation(_))),
            "ref {reference} max {maximum} rolloff {rolloff} was accepted"
        );
    }
}
