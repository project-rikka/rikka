use rikka_format::percent;

#[test]
fn fractions_round_to_whole_percentages() {
    let cases = [
        (0.0, "0%"),
        (0.004, "0%"),
        (0.006, "1%"),
        (0.426, "43%"),
        (1.0, "100%"),
    ];
    for (fraction, expected) in cases {
        assert_eq!(percent(fraction), expected, "{fraction}");
    }
}

#[test]
fn out_of_range_fractions_are_clamped() {
    assert_eq!(percent(-0.5), "0%");
    assert_eq!(percent(1.7), "100%");
    assert_eq!(percent(f32::NAN), "0%");
}
