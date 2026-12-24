use glam::{Vec2, Vec3};
use rikka_mesh_build::revolve;
use rikka_mesh_check::{Faults, Shell, lifted, pressed, sunken};
use rikka_polymesh::Polymesh;

fn ball(radius: f32, height: f32) -> Polymesh {
    let outline: Vec<Vec2> = (0..=12)
        .map(|at| {
            let angle = std::f32::consts::PI * at as f32 / 12.0;
            Vec2::new(
                if at % 12 == 0 {
                    0.0
                } else {
                    angle.sin() * radius
                },
                -angle.cos() * radius,
            )
        })
        .collect();
    revolve(&outline, Vec3::Y * height, 24, false)
        .build("uv")
        .expect("a ball")
}

fn shell(mesh: &Polymesh) -> Shell {
    Shell::new(&mesh.positions, &mesh.triangulate().points(mesh)).expect("a surface")
}

#[test]
fn a_sound_ball_has_no_faults_and_each_damage_is_named() {
    let ball = ball(1.0, 0.0);
    assert!(Faults::of(&ball).with_crossings(&ball).is_empty());

    let mut inverted = ball.clone();
    inverted.flip_faces();
    assert_eq!(
        Faults::of(&inverted).inverted_faces.len(),
        ball.face_count()
    );

    let mut flat = ball.clone();
    let [a, b] = flat.edges[30];
    flat.positions[a as usize] = flat.positions[b as usize];
    assert!(Faults::of(&flat).flat_faces.len() < 3);

    let mut fin = Polymesh::from_polygons(
        vec![Vec3::ZERO, Vec3::X, Vec3::Y, -Vec3::Y, Vec3::Z],
        [[0, 1, 2], [1, 0, 3], [0, 1, 4]],
    );
    assert_eq!(Faults::of(&fin).crowded_edges.len(), 1);
    fin = Polymesh::from_polygons(
        vec![Vec3::ZERO, Vec3::X, Vec3::Y, -Vec3::X, -Vec3::Y],
        [[0, 1, 2], [0, 3, 4]],
    );
    assert_eq!(Faults::of(&fin).pinched_points, [0]);
    fin.edges.push([1, 3]);
    assert_eq!(Faults::of(&fin).loose_edges, [6]);
}

#[test]
fn overlapping_pieces_cross() {
    let mut pair = ball(1.0, 0.0);
    pair.append(&ball(1.0, 0.8));
    assert!(!Faults::of(&pair).with_crossings(&pair).crossings.is_empty());
    let mut apart = ball(1.0, 0.0);
    apart.append(&ball(1.0, 2.5));
    assert!(
        Faults::of(&apart)
            .with_crossings(&apart)
            .crossings
            .is_empty()
    );
}

/// Two walls that face each other, `gap` apart.
fn walls(gap: f32) -> Shell {
    let wall = |x: f32| {
        [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]].map(|[y, z]: [f32; 2]| Vec3::new(x, y, z))
    };
    let points = [wall(0.0), wall(gap)].concat();
    Shell::new(&points, &[[0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7]]).expect("two walls")
}

#[test]
fn a_layer_between_pressed_walls_is_left_out() {
    let (apart, closed) = (walls(0.3), walls(0.004));
    assert!(apart.normal(0).x > 0.9, "the walls look at each other");
    let cloth = [Vec3::new(0.005, 0.5, 0.5)];
    assert_eq!(pressed(&apart, &apart, &cloth), [false]);
    assert_eq!(pressed(&apart, &closed, &cloth), [true]);
}

#[test]
fn a_body_part_above_the_layer_is_no_poke() {
    let floor = |y: f32| {
        let points = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]]
            .map(|[x, z]: [f32; 2]| Vec3::new(x, y, z));
        Shell::new(&points, &[[0, 1, 2], [0, 2, 3]]).expect("a floor")
    };
    let cloth = floor(0.0);
    let ear = shell(&ball(0.02, 0.04));
    let contact = sunken(&ear, &cloth, 0.0, 0.05, &|_| true, &|_| true);
    assert!(contact.is_empty(), "{contact:?}");
    let knee = shell(&ball(0.02, 0.0));
    let contact = sunken(&knee, &cloth, 0.0, 0.05, &|_| true, &|_| true);
    assert!(!contact.pokes.is_empty());
}

#[test]
fn a_layer_that_dips_into_the_body_is_lifted_free() {
    let body = shell(&ball(1.0, 0.0));
    let mut cloth = ball(1.02, 0.0);
    for position in &mut cloth.positions {
        if position.x > 0.6 {
            *position *= 0.93;
        }
    }
    let around = cloth.point_neighbours();
    let start = shell(&cloth);
    let clearance = 0.004;
    let everyone = |_: u32| true;
    let first = sunken(&body, &shell(&cloth), clearance, 0.3, &everyone, &everyone);
    assert!(first.depth() > 0.03);
    for _ in 0..12 {
        let outer = start.moved(cloth.positions.clone()).expect("a surface");
        let contact = sunken(&body, &outer, clearance, 0.3, &everyone, &everyone);
        if contact.is_empty() {
            break;
        }
        for (position, step) in
            cloth
                .positions
                .iter_mut()
                .zip(lifted(&outer, &contact, &around, &|_| 1.0))
        {
            *position += step;
        }
    }
    let left = sunken(&body, &shell(&cloth), clearance, 0.3, &everyone, &everyone);
    assert!(left.depth() < 1e-3, "{} is left", left.depth());
    assert!(cloth.positions.iter().all(|at| at.length() < 1.1));
}
