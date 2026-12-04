use glam::Vec3;
use rikka_pan::StereoMatrix;
use rikka_spatial_audio::Direction;

const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;

#[test]
fn equal_power_panning_by_position_matches_web_audio() {
    let front_left = Vec3::new(-0.5, 0.0, -0.866_025_4);
    let cases = [
        (Vec3::NEG_Z, 0.0, 0.0, [HALF, HALF]),
        (Vec3::X, 90.0, 0.0, [0.0, 1.0]),
        (Vec3::NEG_X, -90.0, 0.0, [1.0, 0.0]),
        (Vec3::Z, -180.0, 0.0, [HALF, HALF]),
        (
            Vec3::new(1.0, 0.0, -1.0),
            45.0,
            0.0,
            [0.382_683_43, 0.923_879_5],
        ),
        (
            Vec3::new(1.0, 0.0, 1.0),
            135.0,
            0.0,
            [0.382_683_43, 0.923_879_5],
        ),
        (
            Vec3::new(-1.0, 0.0, 1.0),
            -135.0,
            0.0,
            [0.923_879_5, 0.382_683_43],
        ),
        (front_left * 3.0, -30.0, 0.0, [0.866_025_4, 0.5]),
        (Vec3::Y, 0.0, 90.0, [HALF, HALF]),
        (Vec3::new(1.0, 1.0, 0.0), 90.0, 45.0, [0.0, 1.0]),
        (Vec3::new(0.0, -1.0, -1.0), 0.0, -45.0, [HALF, HALF]),
        (Vec3::ZERO, 0.0, 0.0, [HALF, HALF]),
    ];
    for (position, azimuth, elevation, gains) in cases {
        let direction = Direction::of(position);
        assert!(
            (direction.azimuth - azimuth).abs() < 1e-4
                && (direction.elevation - elevation).abs() < 1e-4,
            "{position}: {direction:?}"
        );
        let found = StereoMatrix::equal_power(direction.azimuth).apply(1.0, 0.0);
        for (found, expected) in found.iter().zip(gains) {
            assert!(
                (found - expected).abs() <= 1e-6,
                "{position}: {found} != {expected}"
            );
        }
    }
}
