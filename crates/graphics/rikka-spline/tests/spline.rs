use rikka_spline::Spline;

#[test]
fn passes_through_its_points_in_any_order() {
    let spline = Spline::from_points([(1.0, 0.25), (0.0, 0.0), (0.5, 0.75)]);
    for (x, y) in [(0.0, 0.0), (0.5, 0.75), (1.0, 0.25)] {
        assert!((spline.evaluate(x) - y).abs() < 1e-12, "at {x}");
    }
}

#[test]
fn holds_flat_beyond_the_ends_and_is_identity_without_points() {
    let spline = Spline::from_points([(0.25, 0.1), (0.75, 0.9)]);
    assert_eq!(spline.evaluate(0.0), 0.1);
    assert_eq!(spline.evaluate(1.0), 0.9);
    assert_eq!(Spline::from_points([]).evaluate(0.3), 0.3);
}

#[test]
fn two_points_interpolate_linearly() {
    let spline = Spline::from_points([(0.0, 0.0), (1.0, 1.0)]);
    assert!((spline.evaluate(0.4) - 0.4).abs() < 1e-12);
}
