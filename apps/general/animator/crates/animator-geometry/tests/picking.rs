use animator_geometry::{Filter, Hit, PosedMesh, Ray, RestPose, nearest};
use rikka_model_core::glam::Vec3;
use rikka_model_core::{Bounds, MaterialId};

use crate::support::quads;

fn toward_minus_z(x: f32, y: f32) -> Ray {
    Ray {
        origin: Vec3::new(x, y, 5.0),
        direction: Vec3::NEG_Z,
    }
}

#[test]
fn rays_hit_the_nearest_surface_with_its_material() {
    let model = quads(&["front", "back"], &[0.0, -0.2]);
    let posed = PosedMesh::new(&RestPose::new(&model), Filter::All);
    let hit = posed.cast(&toward_minus_z(0.1, 0.5)).expect("a hit");
    assert_eq!(hit.material, Some(MaterialId(0)));
    assert!((hit.distance - 5.0).abs() < 1e-5);
    assert!(hit.point.distance(Vec3::new(0.1, 0.5, 0.0)) < 1e-5);
    assert_eq!(hit.normal, Vec3::Z);
    let behind = Ray {
        origin: Vec3::new(0.1, 0.5, -5.0),
        direction: Vec3::Z,
    };
    let hit = posed.cast(&behind).expect("a hit from behind");
    assert_eq!(hit.material, Some(MaterialId(1)));
    assert_eq!(hit.normal, Vec3::NEG_Z, "normals face the viewer");
    assert!(posed.cast(&toward_minus_z(2.0, 0.5)).is_none());
}

#[test]
fn hidden_materials_let_rays_through() {
    let model = quads(&["front", "back"], &[0.0, -0.2]);
    let hidden = [MaterialId(0)];
    let posed = PosedMesh::new(&RestPose::new(&model), Filter::Except(&hidden));
    let hit = posed
        .cast(&toward_minus_z(0.0, 0.5))
        .expect("the back quad");
    assert_eq!(hit.material, Some(MaterialId(1)));
}

#[test]
fn the_nearest_candidate_wins_and_ties_keep_the_first() {
    let hit = |distance: f32| Hit {
        triangle: 0,
        material: None,
        distance,
        point: Vec3::ZERO,
        normal: Vec3::Y,
    };
    let picked = nearest([("far", hit(3.0)), ("near", hit(1.0)), ("same", hit(1.0))]);
    assert_eq!(picked.map(|(key, _)| key), Some("near"));
    assert!(nearest(Vec::<(u8, Hit)>::new()).is_none());
}

#[test]
fn rays_meet_boxes_and_levels() {
    let bounds = Bounds {
        min: Vec3::splat(-1.0),
        max: Vec3::splat(1.0),
    };
    let ray = toward_minus_z(0.0, 0.0);
    assert!((ray.meets(&bounds).expect("meets") - 4.0).abs() < 1e-5);
    assert!(toward_minus_z(3.0, 0.0).meets(&bounds).is_none());
    let inside = Ray {
        origin: Vec3::ZERO,
        direction: Vec3::X,
    };
    assert_eq!(inside.meets(&bounds), Some(0.0));
    let down = Ray {
        origin: Vec3::new(0.0, 2.0, 0.0),
        direction: Vec3::new(0.0, -1.0, 1.0).normalize(),
    };
    let along = down.onto_level(0.0).expect("reaches the floor");
    assert!(down.at(along).distance(Vec3::new(0.0, 0.0, 2.0)) < 1e-5);
    assert!(toward_minus_z(0.0, 1.0).onto_level(0.0).is_none());
}
