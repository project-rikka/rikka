use animator_wind::WindLevels;
use rikka_model_core::glam::Vec3;

fn heading(yaw: f32, pitch: f32) -> Vec3 {
    WindLevels {
        yaw,
        pitch,
        ..WindLevels::default()
    }
    .direction()
}

#[test]
fn heading_turns_counterclockwise_from_front() {
    assert!(heading(0.0, 0.0).abs_diff_eq(Vec3::NEG_Z, 1e-6));
    assert!(heading(90.0, 0.0).abs_diff_eq(Vec3::NEG_X, 1e-6));
    assert!(heading(180.0, 0.0).abs_diff_eq(Vec3::Z, 1e-6));
    assert!(heading(-90.0, 0.0).abs_diff_eq(Vec3::X, 1e-6));
    assert!(heading(0.0, 90.0).abs_diff_eq(Vec3::Y, 1e-6));
    assert!(
        heading(45.0, -30.0).y < 0.0,
        "a negative pitch blows downward"
    );
}
