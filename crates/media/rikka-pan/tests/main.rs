use rikka_pan::{Channels, StereoMatrix};

const TOLERANCE: f32 = 1e-6;

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;

fn assert_close(found: [f32; 2], expected: [f32; 2], what: &str) {
    for (found, expected) in found.iter().zip(expected) {
        assert!(
            (found - expected).abs() <= TOLERANCE,
            "{what}: {found} != {expected}"
        );
    }
}

#[test]
fn balance_matches_the_stereo_panner_node_for_mono_input() {
    let cases = [
        (-1.0, [1.0, 0.0]),
        (-2.0, [1.0, 0.0]),
        (0.0, [HALF, HALF]),
        (0.5, [0.382_683_43, 0.923_879_5]),
        (1.0, [0.0, 1.0]),
    ];
    for (pan, expected) in cases {
        let matrix = StereoMatrix::balance(pan, Channels::Mono);
        assert_close(
            matrix.apply(1.0, 0.0),
            expected,
            &format!("mono at pan {pan}"),
        );
    }
}

#[test]
fn balance_matches_the_stereo_panner_node_for_stereo_input() {
    let cases = [
        (-1.0, [3.0, 0.0]),
        (-0.5, [1.0 + 2.0 * HALF, 2.0 * HALF]),
        (0.0, [1.0, 2.0]),
        (0.5, [HALF, 2.0 + HALF]),
        (1.0, [0.0, 3.0]),
        (2.0, [0.0, 3.0]),
    ];
    for (pan, expected) in cases {
        let matrix = StereoMatrix::balance(pan, Channels::Stereo);
        assert_close(
            matrix.apply(1.0, 2.0),
            expected,
            &format!("stereo at pan {pan}"),
        );
    }
}

#[test]
fn equal_power_matches_the_panner_node_and_folds_rear_azimuths() {
    let cases = [
        (0.0, [HALF, HALF]),
        (90.0, [0.0, 1.0]),
        (-90.0, [1.0, 0.0]),
        (-30.0, [0.866_025_4, 0.5]),
        (45.0, [0.382_683_43, 0.923_879_5]),
        (135.0, [0.382_683_43, 0.923_879_5]),
        (-150.0, [0.866_025_4, 0.5]),
        (-180.0, [HALF, HALF]),
        (270.0, [HALF, HALF]),
    ];
    for (azimuth, expected) in cases {
        let matrix = StereoMatrix::equal_power(azimuth);
        assert_close(
            matrix.apply(1.0, 0.0),
            expected,
            &format!("azimuth {azimuth}"),
        );
    }
}
