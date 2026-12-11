use animator_screen::{LARGEST_SIDE, SMALLEST_SIDE, projected_extent, view_size};
use glam::{Mat4, Vec2, Vec3};

#[test]
fn views_grow_in_steps_with_their_projected_size() {
    let cases = [
        (
            Vec2::new(10.0, 5.0),
            2.0,
            1920,
            (SMALLEST_SIDE, SMALLEST_SIDE / 2),
        ),
        (Vec2::new(300.0, 150.0), 2.0, 1920, (512, 256)),
        (Vec2::new(300.0, 600.0), 0.5, 1920, (512, 1024)),
        (
            Vec2::new(5000.0, 5000.0),
            1.0,
            1920,
            (LARGEST_SIDE, LARGEST_SIDE),
        ),
        (Vec2::new(900.0, 900.0), 1.0, 600, (512, 512)),
        (Vec2::new(300.0, 300.0), 9.0 / 19.5, 1920, (240, 512)),
    ];
    for (extent, aspect, limit, expected) in cases {
        assert_eq!(
            view_size(extent, aspect, limit),
            expected,
            "{extent} at aspect {aspect} under {limit}"
        );
    }
}

#[test]
fn projected_extent_measures_pixels_and_covers_close_bounds() {
    let view = Vec2::new(200.0, 100.0);
    let extent = projected_extent(
        Mat4::IDENTITY,
        Vec3::new(-0.5, -0.5, 0.0),
        Vec3::new(0.5, 0.5, 0.0),
        view,
    );
    assert!((extent - Vec2::new(100.0, 50.0)).abs().max_element() < 1e-3);
    let behind = Mat4::from_cols_array(&[
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.0,
    ]);
    let around = projected_extent(behind, Vec3::splat(-1.0), Vec3::splat(1.0), view);
    assert_eq!(
        around, view,
        "bounds reaching behind the eye count as the whole view"
    );
}
