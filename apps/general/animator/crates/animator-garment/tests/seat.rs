use std::sync::Arc;

use animator_garment::{CLEARANCE, Drape, Grip, Seating, gather, pins, prepare};
use rikka_model_core::glam::{Mat4, Quat, Vec3};
use rikka_model_core::{Bounds, Instance};
use rikka_physics_tailor::{Budget, Obstacles, Quality};

use crate::support::{standing_sheet, table};

const TOP: f32 = 0.4;

fn table_obstacles() -> Obstacles {
    let instance = Instance::new(Arc::new(table(TOP, 1.0)));
    let mut obstacles = Obstacles::default();
    gather(
        &instance,
        &Bounds {
            min: Vec3::splat(-5.0),
            max: Vec3::splat(5.0),
        },
        &mut obstacles,
    );
    obstacles
}

fn placed(world: Mat4) -> Vec<Vec3> {
    standing_sheet().meshes[0]
        .vertices
        .positions
        .iter()
        .map(|at| world.transform_point3(*at))
        .collect()
}

#[test]
fn laid_garment_lies_face_up_just_above_the_surface() {
    let sheet = standing_sheet();
    let centre = Vec3::new(0.2, 1.0, -0.1);
    let world = Seating::Lay { centre, turn: 0.0 }.seat(&sheet, &[], &table_obstacles());
    let points = placed(world);
    for at in &points {
        assert!(
            (at.y - (TOP + CLEARANCE)).abs() < 1e-4,
            "{at} floats off the table"
        );
    }
    let middle = Bounds::from_points(points.iter().copied()).center();
    assert!((middle.x - centre.x).abs() < 1e-4 && (middle.z - centre.z).abs() < 1e-4);
    let front = world.transform_vector3(Vec3::Z);
    assert!(front.y > 0.99, "the front faces up: {front}");
}

#[test]
fn laid_garment_without_a_surface_rests_on_the_floor() {
    let world = Seating::Lay {
        centre: Vec3::new(3.0, 1.0, 3.0),
        turn: 1.0,
    }
    .seat(&standing_sheet(), &[], &table_obstacles());
    for at in placed(world) {
        assert!((at.y - CLEARANCE).abs() < 1e-4, "{at}");
    }
}

#[test]
fn hung_garment_meets_the_grip_with_its_pins() {
    let sheet = standing_sheet();
    let grip =
        Mat4::from_rotation_translation(Quat::from_rotation_y(0.5), Vec3::new(1.0, 1.6, 0.0));
    let pinned = pins(&sheet, Grip::for_slot(rikka_model_core::PartSlot::Top));
    let world = Seating::Hang { grip }.seat(&sheet, &pinned, &Obstacles::default());
    let top = world.transform_point3(Vec3::new(0.0, 0.5, 0.0));
    assert!(top.distance(Vec3::new(1.0, 1.6, 0.0)) < 1e-4, "{top}");
}

#[test]
fn dropped_garment_rises_out_of_what_is_under_it() {
    let sunk = Mat4::from_translation(Vec3::new(0.0, 0.2, 0.0));
    let world = Seating::Drop { world: sunk }.seat(&standing_sheet(), &[], &table_obstacles());
    let lowest = placed(world).iter().map(|at| at.y).fold(f32::MAX, f32::min);
    assert!((lowest - (TOP + CLEARANCE)).abs() < 1e-4, "{lowest}");
    let high = Mat4::from_translation(Vec3::new(0.0, 0.9, 0.0));
    assert_eq!(
        Seating::Drop { world: high }.seat(&standing_sheet(), &[], &table_obstacles()),
        high
    );
}

#[test]
fn prepared_garment_collides_with_the_scenery_around_it() {
    let sheet = standing_sheet();
    let scenery = [Instance::new(Arc::new(table(TOP, 1.0)))];
    let laid = prepare(
        &sheet,
        Drape::Lay,
        Seating::Lay {
            centre: Vec3::new(0.0, 1.0, 0.0),
            turn: 0.0,
        },
        &scenery,
        Budget::from(Quality::Medium),
    )
    .expect("a laid garment");
    assert!(!laid.asset.body.worn.is_empty(), "the table is an obstacle");
    assert!(
        laid.asset.pieces[0]
            .particles
            .iter()
            .all(|particle| !particle.pinned)
    );
    let local_top = laid
        .world
        .inverse()
        .transform_point3(Vec3::new(0.0, TOP, 0.0));
    assert!(
        laid.asset
            .body
            .vertices
            .iter()
            .any(|vertex| vertex.rest.distance(local_top) < 0.2),
        "obstacles are in the garment's own frame"
    );
    let hung = prepare(
        &sheet,
        Drape::Hang(Grip::for_slot(rikka_model_core::PartSlot::Top)),
        Seating::Hang {
            grip: Mat4::from_translation(Vec3::new(0.0, 1.7, 0.0)),
        },
        &scenery,
        Budget::from(Quality::Medium),
    )
    .expect("a hung garment");
    assert!(
        hung.asset.pieces[0]
            .particles
            .iter()
            .any(|particle| particle.pinned)
    );
}
