use rikka_colorimetry::{Chromaticity, Matrix3, Primaries, bradford};

fn assert_matrix(actual: Matrix3, expected: [[f64; 3]; 3], tolerance: f64, what: &str) {
    for (row, (actual, expected)) in actual.rows().iter().zip(expected).enumerate() {
        for column in 0..3 {
            assert!(
                (actual[column] - expected[column]).abs() <= tolerance,
                "{what}[{row}][{column}] is {}, not {}",
                actual[column],
                expected[column]
            );
        }
    }
}

#[test]
fn srgb_primaries_give_the_iec_matrix() {
    assert_matrix(
        Primaries::SRGB.to_xyz().unwrap(),
        [
            [0.4124, 0.3576, 0.1805],
            [0.2126, 0.7152, 0.0722],
            [0.0193, 0.1192, 0.9505],
        ],
        2.0e-4,
        "sRGB to XYZ",
    );
}

#[test]
fn bt709_to_bt2020_matches_bt2087() {
    let into = Primaries::SRGB.to_xyz().unwrap();
    let from = Primaries::BT2020.to_xyz().unwrap().inverse().unwrap();
    assert_matrix(
        from * into,
        [
            [0.6274, 0.3293, 0.0433],
            [0.0691, 0.9195, 0.0114],
            [0.0164, 0.0880, 0.8956],
        ],
        1.0e-4,
        "BT.709 to BT.2020",
    );
}

#[test]
fn bradford_adapts_d65_to_d50() {
    assert_matrix(
        bradford(Chromaticity::D65, Chromaticity::D50),
        [
            [1.0478, 0.0229, -0.0501],
            [0.0295, 0.9905, -0.0170],
            [-0.0092, 0.0150, 0.7519],
        ],
        1.0e-3,
        "D65 to D50",
    );
    assert!(bradford(Chromaticity::D65, Chromaticity::D65).is_identity(0.0));
}

#[test]
fn planckian_locus_matches_the_cie_tables() {
    let table = [
        (2856.0, 0.4476, 0.4074),
        (4000.0, 0.3805, 0.3768),
        (6500.0, 0.3135, 0.3237),
        (10_000.0, 0.2807, 0.2884),
    ];
    for (kelvin, x, y) in table {
        let white = Chromaticity::planckian(kelvin);
        assert!(
            (white.x - x).abs() <= 1.0e-3 && (white.y - y).abs() <= 1.0e-3,
            "{kelvin} K is ({}, {}), not ({x}, {y})",
            white.x,
            white.y
        );
    }
}

#[test]
fn white_gains_keep_the_own_white_and_warm_a_low_temperature() {
    let own = Primaries::SRGB.white_gains(Chromaticity::D65).unwrap();
    assert!(
        own.iter().all(|gain| (gain - 1.0).abs() < 1.0e-9),
        "{own:?}"
    );

    let [red, green, blue] = Primaries::SRGB
        .white_gains(Chromaticity::planckian(2700.0))
        .unwrap();
    assert!((red - 1.0).abs() < 1.0e-9);
    assert!(blue < green && green < red, "{red} {green} {blue}");

    let deepest = Primaries::SRGB
        .white_gains(Chromaticity::planckian(1000.0))
        .unwrap();
    assert!(
        deepest.iter().all(|gain| (0.0..=1.0).contains(gain)),
        "{deepest:?}"
    );
}

#[test]
fn degenerate_primaries_are_invalid() {
    let collinear = Primaries::new(
        Chromaticity::new(0.2, 0.2),
        Chromaticity::new(0.3, 0.3),
        Chromaticity::new(0.4, 0.4),
        Chromaticity::D65,
    );
    assert!(!collinear.is_valid());
    assert!(Primaries::DISPLAY_P3.is_valid());
}
