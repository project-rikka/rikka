use rikka_colorimetry::Primaries;
use rikka_compositor_night_light::{NEUTRAL_KELVIN, gains};

#[test]
fn neutral_and_warmer_temperatures_keep_red_and_cut_blue() {
    assert_eq!(gains(NEUTRAL_KELVIN, &Primaries::SRGB), [1.0; 3]);
    assert_eq!(gains(9000.0, &Primaries::SRGB), [1.0; 3]);

    let mut previous = [1.0; 3];
    for kelvin in [5500.0, 4500.0, 3500.0, 2500.0, 1700.0] {
        let [red, green, blue] = gains(kelvin, &Primaries::SRGB);
        assert!(
            (red - 1.0).abs() < 1.0e-9,
            "{kelvin} K keeps red, got {red}"
        );
        assert!(blue < green && green < 1.0, "{kelvin} K: {green} {blue}");
        assert!(
            green < previous[1] && blue < previous[2],
            "{kelvin} K warms further"
        );
        previous = [red, green, blue];
    }
}

#[test]
fn wide_gamut_signals_get_their_own_gains() {
    let narrow = gains(3500.0, &Primaries::SRGB);
    let wide = gains(3500.0, &Primaries::BT2020);
    assert_ne!(narrow, wide);
    assert!(wide.iter().all(|gain| (0.0..=1.0).contains(gain)));
}
