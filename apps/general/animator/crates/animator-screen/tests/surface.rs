use animator_screen::{Corner, Surface};
use glam::{Mat4, Quat, Vec2, Vec3};

fn board(width: f32, height: f32, placed: Mat4) -> Vec<[Corner; 3]> {
    let half = width * 0.5;
    let corners = [
        Corner::new(
            placed.transform_point3(Vec3::new(-half, 0.0, 0.0)),
            Vec2::new(0.0, 1.0),
        ),
        Corner::new(
            placed.transform_point3(Vec3::new(half, 0.0, 0.0)),
            Vec2::new(1.0, 1.0),
        ),
        Corner::new(
            placed.transform_point3(Vec3::new(half, height, 0.0)),
            Vec2::new(1.0, 0.0),
        ),
        Corner::new(
            placed.transform_point3(Vec3::new(-half, height, 0.0)),
            Vec2::new(0.0, 0.0),
        ),
    ];
    vec![
        [corners[0], corners[1], corners[2]],
        [corners[0], corners[2], corners[3]],
    ]
}

fn close(one: Vec3, two: Vec3) -> bool {
    (one - two).abs().max_element() < 1e-4
}

#[test]
fn a_board_measures_its_aspect_and_mirror_window() {
    let placed = Mat4::from_scale_rotation_translation(
        Vec3::splat(2.0),
        Quat::from_rotation_y(0.7),
        Vec3::new(1.0, 0.5, -3.0),
    );
    let surface = Surface::measure(board(1.6, 0.9, placed)).expect("a surface");
    assert!(
        (surface.aspect - 1.6 / 0.9).abs() < 1e-4,
        "{}",
        surface.aspect
    );
    let plane = surface.mirror().expect("a flat board mirrors");
    assert!(
        plane.depth < 1e-4,
        "a flat board has no depth: {}",
        plane.depth
    );
    let facing = placed.transform_vector3(Vec3::Z).normalize();
    assert!(
        close(plane.normal, facing),
        "{} against {facing}",
        plane.normal
    );
    let window = plane.window;
    assert!(close(
        window.center,
        placed.transform_point3(Vec3::new(0.0, 0.45, 0.0))
    ));
    assert!((window.half_right.length() - 1.6).abs() < 1e-4);
    assert!((window.half_up.length() - 0.9).abs() < 1e-4);
    assert!(
        window.half_right.dot(placed.transform_vector3(Vec3::X)) > 0.0,
        "the window's right follows the picture's u"
    );
    let eye = plane.center + facing * 2.0 + Vec3::Y;
    let reflected = plane.reflect(eye);
    assert!(close(reflected, plane.center - facing * 2.0 + Vec3::Y));
}

#[test]
fn bent_closed_and_empty_meshes_do_not_mirror() {
    let folded: Vec<[Corner; 3]> = board(1.0, 1.0, Mat4::IDENTITY)
        .into_iter()
        .chain(board(
            1.0,
            1.0,
            Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2),
        ))
        .collect();
    let surface = Surface::measure(folded).expect("a folded surface");
    assert!(surface.mirror().is_none(), "a right-angle fold is too bent");
    assert!(
        surface.plane.is_some_and(|plane| plane.flatness < 0.75),
        "{:?}",
        surface.plane
    );

    let closed: Vec<[Corner; 3]> = board(1.0, 1.0, Mat4::IDENTITY)
        .into_iter()
        .chain(board(1.0, 1.0, Mat4::from_rotation_y(std::f32::consts::PI)))
        .collect();
    let surface = Surface::measure(closed).expect("a closed surface");
    assert!(surface.plane.is_none(), "opposite faces cancel out");

    let line = [[
        Corner::new(Vec3::ZERO, Vec2::ZERO),
        Corner::new(Vec3::X, Vec2::X),
        Corner::new(Vec3::X * 2.0, Vec2::Y),
    ]];
    assert!(
        Surface::measure(line).is_none(),
        "a degenerate mesh has no surface"
    );
    assert!(Surface::measure([]).is_none());
}
