use glam::{Vec2, Vec3};
use rikka_mesh_build::{
    Cap, Chain, Filling, Ring, bridge, fill, loft, resampled, revolve, rims, tube,
};

use crate::support::{assert_solid, assert_sound};

fn ring(height: f32, width: f32) -> Vec<Vec3> {
    let outline = Ring {
        width,
        depth: width * 0.7,
        roundness: 2.0,
    };
    (0..12)
        .map(|at| {
            let point = outline.point(at as f32 / 12.0);
            Vec3::new(point.x, height, -point.y)
        })
        .collect()
}

#[test]
fn a_loft_with_filled_ends_is_a_solid_of_quads() {
    let sections = [ring(0.0, 1.0), ring(1.0, 2.0), ring(2.0, 0.5)];
    let sheet = loft(
        &sections,
        Some(9),
        true,
        Cap::Filled(Filling::Grid),
        Cap::Filled(Filling::Grid),
    )
    .expect("sections");
    assert_eq!(sheet.rows.len(), 9);
    let mesh = sheet.build("uv").expect("a mesh");
    assert_solid(&mesh);
    assert!((0..mesh.face_count()).all(|face| mesh.face_size(face) == 4));
}

#[test]
fn a_revolved_outline_closes_at_its_tips() {
    let outline = [
        Vec2::new(0.0, 0.0),
        Vec2::new(1.0, 0.5),
        Vec2::new(0.6, 1.5),
        Vec2::new(0.0, 2.0),
    ];
    let mesh = revolve(&outline, Vec3::ZERO, 16, false)
        .build("uv")
        .expect("a vase");
    assert_solid(&mesh);
}

#[test]
fn a_tube_follows_its_path_and_ends_in_a_tip() {
    let path = resampled(
        &[
            Vec3::ZERO,
            Vec3::new(0.2, 1.0, 0.0),
            Vec3::new(1.0, 1.5, 0.4),
        ],
        10,
        false,
    )
    .expect("a path");
    let mesh = tube(
        &path,
        None,
        false,
        &|share| {
            let ring = Ring {
                width: 0.2 * (1.0 - share),
                depth: 0.1 * (1.0 - share),
                roundness: 2.0,
            };
            (0..8).map(|at| ring.point(at as f32 / 8.0)).collect()
        },
        Cap::Filled(Filling::Polygon),
        Cap::Open,
    )
    .build("uv")
    .expect("a lock of hair");
    assert_solid(&mesh);
    let tip = mesh.positions[mesh.positions.len() - 1];
    assert!(tip.distance(Vec3::new(1.0, 1.5, 0.4)) < 1e-4);
}

#[test]
fn rims_of_different_sizes_are_bridged_without_gaps() {
    let lower = loft(
        &[ring(0.0, 1.0), ring(0.5, 1.0)],
        None,
        true,
        Cap::Open,
        Cap::Open,
    )
    .and_then(|sheet| sheet.build("uv"))
    .expect("a lower tube");
    let finer = |height: f32| -> Vec<Vec3> {
        (0..18)
            .map(|at| {
                let angle = at as f32 / 18.0 * std::f32::consts::TAU;
                Vec3::new(angle.cos() * 0.3, height, -angle.sin() * 0.3)
            })
            .collect()
    };
    let upper = loft(&[finer(1.0), finer(1.5)], None, true, Cap::Open, Cap::Open)
        .and_then(|sheet| sheet.build("uv"))
        .expect("an upper tube");
    let mut both = lower;
    both.append(&upper);
    let facing = |height: f32| -> Chain {
        rims(&both)
            .into_iter()
            .find(|rim| (both.positions[rim.points[0] as usize].y - height).abs() < 1e-4)
            .expect("a rim")
    };
    let joined = bridge(&both, &facing(0.5), &facing(1.0), 3).expect("a bridge");
    assert_sound(&joined.mesh);
    let mut mesh = joined.mesh;
    assert_eq!(rims(&mesh).len(), 2);
    while let Some(rim) = rims(&mesh).first() {
        mesh = fill(&mesh, rim, Filling::Fan).expect("a lid").mesh;
    }
    assert_solid(&mesh);
}
