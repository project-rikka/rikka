use rikka_types::OutputScale;

#[test]
fn logical_length_is_the_smallest_that_covers_every_pixel() {
    for numerator in 60..=480 {
        let scale = OutputScale::nearest(f64::from(numerator) / 120.0);
        assert_eq!(Some(scale), OutputScale::from_numerator(numerator));
        let shown = |logical: i32| scale.pixels(logical.unsigned_abs()).cast_signed();
        for pixels in [
            1, 2, 600, 768, 800, 1080, 1200, 1366, 1440, 1600, 1920, 2560, 3840,
        ] {
            let logical = scale.covering(pixels);
            assert!(shown(logical) >= pixels);
            assert!(shown(logical - 1) < pixels);
        }
    }
}

#[test]
fn scale_is_told_from_the_size_an_output_is_shown_at() {
    for numerator in [120, 150, 160, 180, 204, 210, 300] {
        let scale = OutputScale::from_numerator(numerator).unwrap();
        for mode in [(1920, 1080), (1080, 1920), (3840, 2160)] {
            let logical = (scale.covering(mode.0), scale.covering(mode.1));
            assert_eq!(OutputScale::between(mode, logical), Some(scale));
        }
    }
    assert_eq!(OutputScale::between((1920, 1080), (0, 0)), None);
}

#[test]
fn factors_settle_on_the_steps_clients_are_told() {
    let cases = [
        (1.33, 160, 2),
        (1.25, 150, 2),
        (1.0, 120, 1),
        (2.0, 240, 2),
        (0.5, 60, 1),
        (f64::NAN, 120, 1),
        (-1.0, 120, 1),
        (0.0, 120, 1),
    ];
    for (factor, numerator, integer) in cases {
        let scale = OutputScale::nearest(factor);
        assert_eq!(
            (scale.numerator(), scale.integer()),
            (numerator, integer),
            "{factor}"
        );
    }
}
