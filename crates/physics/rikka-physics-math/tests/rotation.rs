use rikka_physics_math::{Mat3, Quat, Vec3, quat_between, quat_from_basis};

#[test]
fn rotations_map_vectors_and_bases_round_trip() {
    let pairs = [
        (Vec3::X, Vec3::Y),
        (Vec3::X, -Vec3::X),
        (
            Vec3::new(0.3, 0.4, -0.2).normalize(),
            Vec3::new(-0.8, 0.1, 0.3).normalize(),
        ),
    ];
    for (from, to) in pairs {
        assert!((quat_between(from, to) * from - to).length() < 1e-5);
    }
    let q = Quat::from_euler(glam::EulerRot::XYZ, 0.4, -2.1, 2.9);
    assert!(quat_from_basis(Mat3::from_quat(q)).dot(q).abs() > 1.0 - 1e-6);
}
