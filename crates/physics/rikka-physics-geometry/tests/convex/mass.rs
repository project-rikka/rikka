use std::f32::consts::PI;

use rikka_physics_math::{Mat3, Vec3};

use crate::support::{close, close_vec};
use rikka_physics_geometry::{MassData, ShapeGeometry, Sphere};

fn assert_mass(actual: MassData, expected: MassData, tolerance: f32) {
    assert!(
        close(actual.mass, expected.mass, tolerance),
        "{actual:?} != {expected:?}"
    );
    assert!(
        close_vec(actual.center, expected.center, tolerance),
        "{actual:?} != {expected:?}"
    );
    for column in 0..3 {
        assert!(
            close_vec(
                actual.inertia.col(column),
                expected.inertia.col(column),
                tolerance
            ),
            "{actual:?} != {expected:?}"
        );
    }
}

#[test]
fn sphere_matches_formula() {
    let sphere = Sphere::with_center(Vec3::new(1.0, 2.0, 3.0), 0.5);
    let mass = 2.0 * 4.0 / 3.0 * PI * 0.125;
    let expected = MassData {
        mass,
        center: sphere.center,
        inertia: Mat3::from_diagonal(Vec3::splat(0.4 * mass * 0.25)),
    };
    assert_mass(sphere.mass(2.0), expected, 1.0e-5);
}
